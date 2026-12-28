use image::codecs::jpeg::JpegEncoder;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, RgbaImage};
use odist_interchange::{Asset, Assets, MAX_ASSET_BYTES, Picture};
use odist_layout::PictureState;
use odist_pdf::Photo;
use odist_scene::Bitmap;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::io::Cursor;
use std::mem;
use std::sync::Arc;

const LONGEST_DRAWN_SIDE: u32 = 2560;
const JPEG_QUALITY: u8 = 95;
const LONGEST_SIDE: u32 = 65_535;
const MOST_MEMORY_TO_DECODE: u64 = 1 << 30;
const MOST_MEMORY_KEPT: usize = 128 << 20;
const KEPT_FORMATS: [ImageFormat; 4] = [
    ImageFormat::Png,
    ImageFormat::Jpeg,
    ImageFormat::Gif,
    ImageFormat::WebP,
];
const CONVERTED_FORMATS: [ImageFormat; 3] = [ImageFormat::Bmp, ImageFormat::Ico, ImageFormat::Tiff];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportedPicture {
    pub asset: Asset,
    pub picture: Picture,
}

pub fn imported_picture(bytes: &[u8]) -> Option<ImportedPicture> {
    if bytes.len() > MAX_ASSET_BYTES {
        return None;
    }
    let (format, image) = shown(bytes)?;
    let asset = if KEPT_FORMATS.contains(&format) {
        Asset::image(format.to_mime_type(), bytes)?
    } else if CONVERTED_FORMATS.contains(&format) {
        Asset::image(ImageFormat::Png.to_mime_type(), &as_png(&image)?)?
    } else {
        return None;
    };
    let picture = Picture {
        asset: asset.id(),
        pixel_width: image.width(),
        pixel_height: image.height(),
        description: String::new(),
    };
    let imported = ImportedPicture { asset, picture };
    Some(imported).filter(|imported| imported.picture.is_valid())
}

pub fn picture_of_pixels(width: u32, height: u32, rgba: Vec<u8>) -> Option<ImportedPicture> {
    let image = RgbaImage::from_raw(width, height, rgba)?;
    imported_picture(&as_png(&image.into())?)
}

fn as_png(image: &DynamicImage) -> Option<Vec<u8>> {
    let write = |image: &DynamicImage| {
        let mut bytes = Cursor::new(Vec::new());
        image.write_to(&mut bytes, ImageFormat::Png).ok()?;
        Some(bytes.into_inner())
    };
    write(image).or_else(|| write(&image.to_rgba8().into()))
}

pub(crate) fn drawn_everywhere(asset: &Asset) -> Option<Asset> {
    let format = image::guess_format(&asset.bytes).ok()?;
    if matches!(format, ImageFormat::Png | ImageFormat::Gif) {
        return Some(asset.clone());
    }
    let (_, image, orientation) = opened(&asset.bytes)?;
    if format != ImageFormat::Jpeg {
        return Asset::image(ImageFormat::Png.to_mime_type(), &as_png(&image)?);
    }
    if orientation == Orientation::NoTransforms {
        return Some(asset.clone());
    }
    let mut image = image;
    image.apply_orientation(orientation);
    let mut bytes = Vec::new();
    let mut writer = JpegEncoder::new_with_quality(&mut bytes, JPEG_QUALITY);
    writer.encode_image(&image.into_rgb8()).ok()?;
    Asset::image(format.to_mime_type(), &bytes)
}

pub fn decoded(asset: &Asset) -> Option<Bitmap> {
    let (format, mut image, orientation) = opened(&asset.bytes)?;
    if !KEPT_FORMATS.contains(&format) {
        return None;
    }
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

fn shown(bytes: &[u8]) -> Option<(ImageFormat, DynamicImage)> {
    let (format, mut image, orientation) = opened(bytes)?;
    image.apply_orientation(orientation);
    Some((format, image))
}

fn opened(bytes: &[u8]) -> Option<(ImageFormat, DynamicImage, Orientation)> {
    let reader = ImageReader::new(Cursor::new(bytes));
    let mut reader = reader.with_guessed_format().ok()?;
    let format = reader.format()?;
    if !KEPT_FORMATS.contains(&format) && !CONVERTED_FORMATS.contains(&format) {
        return None;
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(LONGEST_SIDE);
    limits.max_image_height = Some(LONGEST_SIDE);
    limits.max_alloc = Some(MOST_MEMORY_TO_DECODE);
    reader.limits(limits.clone());
    let mut decoder = reader.into_decoder().ok()?;
    limits.reserve(decoder.total_bytes()).ok()?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let image = DynamicImage::from_decoder(decoder).ok()?;
    Some((format, image, orientation))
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
