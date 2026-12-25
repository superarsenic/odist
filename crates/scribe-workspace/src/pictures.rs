use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};
use scribe_interchange::{Asset, Assets};
use scribe_layout::PictureState;
use scribe_pdf::Photo;
use scribe_scene::Bitmap;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::io::Cursor;
use std::mem;
use std::sync::Arc;

const LONGEST_DRAWN_SIDE: u32 = 2560;
const LONGEST_SIDE: u32 = 65_535;
const MOST_MEMORY_TO_DECODE: u64 = 1 << 30;
const MOST_MEMORY_KEPT: usize = 128 << 20;

pub fn decoded(asset: &Asset) -> Option<Bitmap> {
    let reader = ImageReader::new(Cursor::new(&asset.bytes[..]));
    let mut reader = reader.with_guessed_format().ok()?;
    let is_known = matches!(
        reader.format()?,
        ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Gif | ImageFormat::WebP
    );
    let mut limits = Limits::default();
    limits.max_image_width = Some(LONGEST_SIDE);
    limits.max_image_height = Some(LONGEST_SIDE);
    limits.max_alloc = Some(MOST_MEMORY_TO_DECODE);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok().filter(|_| is_known)?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    if image.width().max(image.height()) > LONGEST_DRAWN_SIDE {
        image = image.thumbnail(LONGEST_DRAWN_SIDE, LONGEST_DRAWN_SIDE);
    }
    image.apply_orientation(orientation);
    let image = image.into_rgba8();
    Some(Bitmap {
        width: image.width(),
        height: image.height(),
        rgba: image.into_raw(),
    })
}

struct Kept {
    asset: String,
    bitmap: Arc<Bitmap>,
    is_on_page: bool,
}

#[derive(Default)]
struct Shown {
    kept: Vec<Kept>,
    missing: BTreeSet<String>,
}

pub(crate) struct ChapterPictures {
    assets: Assets,
    shown: RefCell<Shown>,
}

impl ChapterPictures {
    pub(crate) fn new(assets: Assets) -> Self {
        Self {
            assets,
            shown: RefCell::default(),
        }
    }

    pub(crate) fn state_of(&self, asset: &str) -> PictureState {
        let mut shown = self.shown.borrow_mut();
        if let Some(place) = shown.kept.iter().position(|kept| kept.asset == asset) {
            let mut kept = shown.kept.remove(place);
            kept.is_on_page = true;
            let bitmap = kept.bitmap.clone();
            shown.kept.push(kept);
            return PictureState::Ready(bitmap);
        }
        let Some(bitmap) = self.assets.get(asset).and_then(decoded) else {
            shown.missing.insert(asset.to_owned());
            return PictureState::Missing;
        };
        let bitmap = Arc::new(bitmap);
        shown.kept.push(Kept {
            asset: asset.to_owned(),
            bitmap: bitmap.clone(),
            is_on_page: true,
        });
        PictureState::Ready(bitmap)
    }

    pub(crate) fn photos_on_page(&self) -> Vec<Photo> {
        let shown = self.shown.borrow();
        let on_page = shown.kept.iter().filter(|kept| kept.is_on_page);
        on_page
            .filter_map(|kept| {
                let asset = self.assets.get(&kept.asset)?;
                let is_jpeg = image::guess_format(&asset.bytes).ok()? == ImageFormat::Jpeg;
                is_jpeg.then(|| Photo {
                    bitmap: kept.bitmap.clone(),
                    jpeg: Arc::new(asset.bytes.clone()),
                })
            })
            .collect()
    }

    pub(crate) fn finish_page(&mut self) -> BTreeSet<String> {
        let shown = self.shown.get_mut();
        let mut room = MOST_MEMORY_KEPT;
        let mut kept = Vec::new();
        for mut one in shown.kept.drain(..).rev() {
            let size = one.bitmap.rgba.len();
            if size <= room {
                room -= size;
                one.is_on_page = false;
                kept.push(one);
            }
        }
        kept.reverse();
        shown.kept = kept;
        mem::take(&mut shown.missing)
    }
}
