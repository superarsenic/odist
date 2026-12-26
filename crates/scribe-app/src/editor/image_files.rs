use super::images::ImageForm;
use super::notice::Notice;
use super::pasting::PicturesPasted;
use super::view::EditorView;
use crate::platform::{CopiedImage, clipboard, dialogs};
use gpui::{AppContext, Context, ExternalPaths, Window};
use scribe_core::Selection;
use scribe_interchange::{Assets, MAX_ASSET_BYTES};
use scribe_workspace::{ImportedPicture, imported_picture, picture_of_pixels};
use std::any::Any;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

const SUFFIXES: [&str; 9] = [
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "tif", "tiff",
];

#[derive(Clone, Debug)]
pub enum PictureSource {
    Files(Vec<PathBuf>),
    Image(CopiedImage),
}

struct Found {
    pictures: Vec<ImportedPicture>,
    problem: Option<Notice>,
}

impl PictureSource {
    fn read(self) -> Found {
        match self {
            Self::Files(files) => read_files(&files),
            Self::Image(image) => {
                let picture = picture_of_pixels(image.width, image.height, image.rgba);
                Found {
                    problem: picture.is_none().then_some(Notice::NotPasted),
                    pictures: picture.into_iter().collect(),
                }
            }
        }
    }
}

fn read_files(files: &[PathBuf]) -> Found {
    let mut pictures = Vec::new();
    let mut refused = Vec::new();
    for file in files {
        match contents_of(file).and_then(|bytes| imported_picture(&bytes)) {
            Some(picture) => pictures.push(picture),
            None => {
                let name = file.file_name().unwrap_or(file.as_os_str());
                refused.push(name.to_string_lossy().into_owned());
            }
        }
    }
    Found {
        pictures,
        problem: (!refused.is_empty()).then_some(Notice::ImagesRefused(refused)),
    }
}

fn contents_of(path: &Path) -> Option<Vec<u8>> {
    if !path.metadata().ok()?.is_file() {
        return None;
    }
    let most = MAX_ASSET_BYTES as u64 + 1;
    let mut bytes = Vec::new();
    let file = File::open(path).ok()?;
    file.take(most).read_to_end(&mut bytes).ok()?;
    (bytes.len() <= MAX_ASSET_BYTES).then_some(bytes)
}

fn are_images(files: &[PathBuf]) -> bool {
    let is_image = |file: &PathBuf| {
        let suffix = file.extension().map(|suffix| suffix.to_string_lossy());
        suffix.is_some_and(|suffix| SUFFIXES.contains(&suffix.to_lowercase().as_str()))
    };
    !files.is_empty() && files.iter().all(is_image)
}

pub fn can_drop(dragged: &dyn Any) -> bool {
    let files = dragged.downcast_ref::<ExternalPaths>();
    files.is_some_and(|files| are_images(files.paths()))
}

impl EditorView {
    pub(super) fn choose_images(
        &mut self,
        form: ImageForm,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let choosing = dialogs(cx).choose_files("Insert", cx);
        cx.spawn_in(window, async move |view, cx| {
            let chosen = choosing.await;
            let _ = view.update_in(cx, |view, window, cx| match chosen {
                Ok(files) if files.is_empty() => {}
                Ok(files) => view.insert_images(PictureSource::Files(files), form, window, cx),
                Err(error) => cx.emit(Notice::NothingChosen(error)),
            });
        })
        .detach();
    }

    pub fn insert_images(
        &mut self,
        source: PictureSource,
        form: ImageForm,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let reading = cx.background_spawn(async move { source.read() });
        cx.spawn_in(window, async move |view, cx| {
            let found = reading.await;
            let _ = view.update_in(cx, |view, window, cx| {
                view.insert_found(found, form, window, cx);
            });
        })
        .detach();
    }

    fn insert_found(
        &mut self,
        found: Found,
        form: ImageForm,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !found.pictures.is_empty() {
            self.accept_composition(window, cx);
            let pictures = found.pictures.iter();
            let pictures = pictures.map(|found| found.picture.clone()).collect();
            let earlier = self.page.revision();
            self.change(window, cx, |page| page.insert_pictures(pictures, form));
            if self.page.revision() != earlier {
                let assets = found.pictures.into_iter();
                let assets: Assets = assets
                    .map(|found| (found.picture.asset, found.asset))
                    .collect();
                cx.emit(PicturesPasted(assets));
            }
        }
        if let Some(problem) = found.problem {
            cx.emit(problem);
        }
    }

    pub(super) fn paste_files(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let files = clipboard(cx).map(|clipboard| clipboard.files());
        let Some(files) = files.filter(|files| are_images(files)) else {
            return false;
        };
        let form = ImageForm::OnItsOwnLine;
        self.insert_images(PictureSource::Files(files), form, window, cx);
        true
    }

    pub(super) fn paste_image(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let image = clipboard(cx).and_then(|clipboard| clipboard.image());
        let Some(image) = image else {
            return false;
        };
        let form = ImageForm::OnItsOwnLine;
        self.insert_images(PictureSource::Image(image), form, window, cx);
        true
    }

    pub(super) fn drop_files(
        &mut self,
        dropped: &ExternalPaths,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.accept_composition(window, cx);
        let place = self.on_page(window.mouse_position());
        if let Some(hit) = self.page.layout_mut().hit_test(place) {
            self.change(window, cx, |page| {
                page.select_without_scrolling(Selection::at(hit));
                Ok(())
            });
        }
        window.focus(&self.focus, cx);
        let files = PictureSource::Files(dropped.paths().to_vec());
        self.insert_images(files, ImageForm::OnItsOwnLine, window, cx);
    }
}
