use super::computer::Computer;
use super::mailbox::mailbox;
use super::problem::{Problem, in_plain_words};
use super::project::{Project, ProjectEvent};
use gpui::{App, AppContext, Context, SharedString, Task};
use odist_core::edit::{with_language_in_text, without_tags};
use odist_core::{Document, Id, PageSetup, StyleSheet};
use odist_interchange::{Assets, assets_used_by};
use odist_store::{StoreError, files_beside, read_with_pictures};
use odist_text::Typesetter;
use odist_workspace::{
    Cancel, ChapterContents, Date, FileExport, MissingPicture, OfficeExportError, OfficeKind,
    OfficeLook, PdfExport, PdfLook, PdfPlan, Progress, ProjectPath, Switch, export_office,
    export_pdf, write_files,
};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

const MOST_MEMORY_KEPT: usize = 256 << 20;
const FAILED: &str = "The export failed";
const WITHOUT_IMAGES: &str = "Exported without some images";
const NO_PRINT: &str = "The pages were not prepared";
const PRINT_FOLDER: &str = "Print";
const ANOTHER_EXPORT: &str =
    "Another export is still being written. Try again when it is finished.";

pub type ExportEnd = Result<(), String>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Purpose {
    Export,
    Print,
}

fn make_room_for_print(file: &Path) {
    let Some(folder) = file.parent() else {
        return;
    };
    let former = folder.parent().and_then(|place| fs::read_dir(place).ok());
    for former in former.into_iter().flatten().flatten() {
        let _ = fs::remove_dir_all(former.path());
    }
    let _ = fs::create_dir_all(folder);
}

pub(super) struct Exporting {
    status: SharedString,
    cancel: Cancel,
    _work: Task<()>,
}

impl Drop for Exporting {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

pub struct ChapterReader {
    folder: PathBuf,
    computer: Arc<Computer>,
    for_office: bool,
    keeps_tags: bool,
    known: HashMap<ProjectPath, ChapterContents>,
    kept: usize,
}

impl ChapterReader {
    pub fn read(&mut self, chapter: &ProjectPath) -> Result<ChapterContents, String> {
        if let Some(known) = self.known.get(chapter) {
            return Ok(known.clone());
        }
        let path = chapter.inside(&self.folder);
        let contents = self
            .read_closed(&path)
            .map_err(|error| in_plain_words(&error))?;
        let pictures = contents.assets.values();
        let size: usize = pictures.map(|picture| picture.bytes.len()).sum();
        if self.kept + size <= MOST_MEMORY_KEPT {
            self.kept += size;
            self.known.insert(chapter.clone(), contents.clone());
        }
        Ok(contents)
    }

    fn read_closed(&self, path: &Path) -> Result<ChapterContents, StoreError> {
        if !path.is_file() {
            return Err(StoreError::Missing);
        }
        let is_all_in_the_file =
            !self.computer.folders.is_shared(path) && files_beside(path).is_empty();
        if is_all_in_the_file {
            let (document, assets) = read_with_pictures(path)?;
            return Ok(self.contents(document, assets));
        }
        let store = self.computer.open(path)?.store;
        let document = store.document().clone();
        let mut assets = Assets::new();
        for id in assets_used_by(&document) {
            if let Ok(Some(picture)) = store.asset(id) {
                assets.insert(id.to_owned(), picture);
            }
        }
        store.close()?;
        Ok(self.contents(document, assets))
    }

    fn contents(&self, document: Document, assets: Assets) -> ChapterContents {
        let document = if self.keeps_tags {
            document
        } else {
            without_tags(&document)
        };
        if self.for_office {
            ChapterContents::new(with_language_in_text(&document), assets)
        } else {
            ChapterContents::accepted(document, assets)
        }
    }
}

fn missing_text(missing: &[MissingPicture]) -> String {
    let lines = missing.iter().map(|picture| {
        let place = picture
            .page
            .map_or_else(String::new, |page| format!(", page {page}"));
        format!(
            "{}{place}: {}",
            picture.chapter.title(),
            picture.description
        )
    });
    lines.collect::<Vec<_>>().join("\n")
}

impl Project {
    pub fn reader_of(
        &self,
        chapters: &[ProjectPath],
        with_tags: bool,
        cx: &App,
    ) -> Option<Task<ChapterReader>> {
        self.reader(chapters, false, with_tags, cx)
    }

    pub fn has_tags(&self) -> bool {
        self.settings()
            .is_some_and(|settings| settings.is_on(Switch::TagsExtension))
    }

    fn reader(
        &self,
        chapters: &[ProjectPath],
        for_office: bool,
        with_tags: bool,
        cx: &App,
    ) -> Option<Task<ChapterReader>> {
        let mut reader = ChapterReader {
            folder: self.folder()?.to_owned(),
            computer: self.computer().clone(),
            for_office,
            keeps_tags: with_tags || !self.has_tags(),
            known: HashMap::new(),
            kept: 0,
        };
        let mut open = Vec::new();
        for chapter in chapters {
            let path = chapter.inside(&reader.folder);
            let Some(shown) = self.chapter_at(&path, cx) else {
                continue;
            };
            let shown = shown.read(cx);
            let document = shown.view().read(cx).page().document().clone();
            let used = assets_used_by(&document).into_iter();
            let pictures: Vec<_> = used
                .map(|id| (id.to_owned(), shown.read_picture(id, cx)))
                .collect();
            open.push((chapter.clone(), document, pictures));
        }
        Some(cx.spawn(async move |_| {
            for (chapter, document, pictures) in open {
                let mut assets = Assets::new();
                for (id, reading) in pictures {
                    if let Some(picture) = reading.await {
                        assets.insert(id, picture);
                    }
                }
                let contents = reader.contents(document, assets);
                reader.known.insert(chapter, contents);
            }
            reader
        }))
    }

    pub fn export_status(&self) -> Option<SharedString> {
        self.exporting
            .as_ref()
            .map(|exporting| exporting.status.clone())
    }

    fn tell_exported(name: &str, missing: &[MissingPicture], cx: &mut Context<Self>) {
        cx.emit(ProjectEvent::Message(format!("Exported {name}").into()));
        Self::tell_missing(missing, cx);
    }

    fn tell_missing(missing: &[MissingPicture], cx: &mut Context<Self>) {
        if !missing.is_empty() {
            let problem = Problem::plain(WITHOUT_IMAGES, missing_text(missing));
            cx.emit(ProjectEvent::Problem(problem));
        }
    }

    pub fn export_files(
        &self,
        mut files: Vec<FileExport>,
        name: String,
        cx: &mut Context<Self>,
    ) -> Task<ExportEnd> {
        let chapters: Vec<_> = files.iter().map(|file| file.chapter.clone()).collect();
        let has_tags = self.has_tags();
        for file in &mut files {
            file.with_tags &= has_tags;
        }
        let with_tags = files.iter().any(|file| file.with_tags);
        let Some(reader) = self.reader_of(&chapters, with_tags, cx) else {
            return Task::ready(Ok(()));
        };
        let sheet = StyleSheet::new(self.styles().clone());
        cx.spawn(async move |project, cx| {
            let mut reader = reader.await;
            let writing = cx.background_spawn(async move {
                write_files(&files, &sheet, |chapter| reader.read(chapter))
            });
            let written = writing.await.map_err(|stopped| stopped.to_string())?;
            let _ = project.update(cx, |_, cx| {
                Self::tell_exported(&name, &written.missing_pictures, cx);
            });
            Ok(())
        })
    }

    pub fn export_pdf(
        &mut self,
        file: PathBuf,
        plan: PdfPlan,
        with_tags: bool,
        cx: &mut Context<Self>,
    ) -> ExportEnd {
        self.write_pdf(file, plan, with_tags, Purpose::Export, cx)
    }

    pub fn print(&mut self, plan: PdfPlan, cx: &mut Context<Self>) -> ExportEnd {
        let place = self.computer().folders.data().join(PRINT_FOLDER);
        let name = format!("{}.pdf", plan.title);
        let file = place.join(Id::generate().to_string()).join(name);
        self.write_pdf(file, plan, false, Purpose::Print, cx)
    }

    fn write_pdf(
        &mut self,
        file: PathBuf,
        plan: PdfPlan,
        with_tags: bool,
        purpose: Purpose,
        cx: &mut Context<Self>,
    ) -> ExportEnd {
        if self.exporting.is_some() {
            return Err(ANOTHER_EXPORT.to_owned());
        }
        let Some(reader) = self.reader_of(&plan.chapters, with_tags, cx) else {
            return Ok(());
        };
        let look = self.printed_look(cx);
        let name = file.file_name().unwrap_or(file.as_os_str());
        let name = name.to_string_lossy().into_owned();
        let cancel = Cancel::default();
        let is_cancelled = cancel.clone();
        let (sender, mut steps) = mailbox();
        let work = cx.spawn(async move |project, cx| {
            let mut reader = reader.await;
            let made = file.clone();
            let writing = cx.background_spawn(async move {
                if purpose == Purpose::Print {
                    make_room_for_print(&file);
                }
                let export =
                    PdfExport::new(plan, look, |chapter: &ProjectPath| reader.read(chapter));
                export_pdf(&file, export, &is_cancelled, |step| sender.send(step))
            });
            while let Some(step) = steps.next().await {
                if let Progress::Pages(pages) = step {
                    let _ = project.update(cx, |project, cx| project.show_pages(pages, cx));
                }
            }
            let written = writing.await;
            let _ = project.update(cx, |project, cx| {
                project.exporting = None;
                match written {
                    Ok(written) => match purpose {
                        Purpose::Export => {
                            Self::tell_exported(&name, &written.missing_pictures, cx);
                        }
                        Purpose::Print => {
                            Self::tell_missing(&written.missing_pictures, cx);
                            cx.emit(ProjectEvent::ReadyToPrint(made));
                        }
                    },
                    Err(error) => {
                        let title = match purpose {
                            Purpose::Export => FAILED,
                            Purpose::Print => NO_PRINT,
                        };
                        let problem = Problem::plain(title, error.to_string());
                        cx.emit(ProjectEvent::Problem(problem));
                    }
                }
                cx.notify();
            });
        });
        self.exporting = Some(Exporting {
            status: "Exporting PDF…".into(),
            cancel,
            _work: work,
        });
        cx.notify();
        Ok(())
    }

    fn printed_look(&self, cx: &App) -> PdfLook {
        PdfLook {
            setup: PageSetup {
                pageless: false,
                ..self.page_setup().clone()
            },
            styles: Arc::clone(self.shared_styles()),
            typesetter: Typesetter::new(self.fonts().clone()),
            language: Some(self.language(cx)),
            created: Some(Date::from(SystemTime::now())),
        }
    }

    pub fn export_office(
        &mut self,
        file: PathBuf,
        kind: OfficeKind,
        plan: PdfPlan,
        with_tags: bool,
        cx: &mut Context<Self>,
    ) -> ExportEnd {
        if self.exporting.is_some() {
            return Err(ANOTHER_EXPORT.to_owned());
        }
        let Some(reader) = self.reader(&plan.chapters, true, with_tags, cx) else {
            return Ok(());
        };
        let since = SystemTime::now().duration_since(UNIX_EPOCH).ok();
        let look = OfficeLook {
            pages: self.printed_look(cx),
            sheet: StyleSheet::new(self.styles().clone()),
            created_ms: since.and_then(|since| i64::try_from(since.as_millis()).ok()),
        };
        let name = file.file_name().unwrap_or(file.as_os_str());
        let name = name.to_string_lossy().into_owned();
        let cancel = Cancel::default();
        let is_cancelled = cancel.clone();
        let work = cx.spawn(async move |project, cx| {
            let mut reader = reader.await;
            let writing = cx.background_spawn(async move {
                let read = |chapter: &ProjectPath| reader.read(chapter);
                export_office((&file, kind), plan, look, read, &is_cancelled)
            });
            let written = writing.await;
            let _ = project.update(cx, |project, cx| {
                project.exporting = None;
                match written {
                    Ok(missing) => Self::tell_exported(&name, &missing, cx),
                    Err(OfficeExportError::Cancelled) => {}
                    Err(error) => {
                        let problem = Problem::plain(FAILED, error.to_string());
                        cx.emit(ProjectEvent::Problem(problem));
                    }
                }
                cx.notify();
            });
        });
        self.exporting = Some(Exporting {
            status: match kind {
                OfficeKind::Word => "Exporting Word…".into(),
                OfficeKind::OpenDocument => "Exporting LibreOffice…".into(),
            },
            cancel,
            _work: work,
        });
        cx.notify();
        Ok(())
    }

    fn show_pages(&mut self, pages: usize, cx: &mut Context<Self>) {
        if let Some(exporting) = &mut self.exporting {
            exporting.status = format!("Exporting PDF: page {pages}").into();
            cx.notify();
        }
    }
}
