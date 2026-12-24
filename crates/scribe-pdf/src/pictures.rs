use crate::page::Photo;
use image::codecs::jpeg::JpegDecoder;
use image::metadata::Orientation;
use image::{ExtendedColorType, ImageDecoder};
use krilla::Data;
use krilla::image::Image;
use scribe_scene::Bitmap;
use std::io::Cursor;
use std::sync::{Arc, Weak};

const CHANNELS: usize = 4;

struct KnownPicture {
    bitmap: Weak<Bitmap>,
    image: Option<Image>,
}

#[derive(Default)]
pub(crate) struct Pictures {
    known: Vec<KnownPicture>,
}

impl Pictures {
    pub(crate) fn get(&mut self, bitmap: &Arc<Bitmap>, photos: &[Photo]) -> Option<Image> {
        let known = self.known.iter().find(|known| {
            let still = known.bitmap.upgrade();
            still.is_some_and(|still| Arc::ptr_eq(&still, bitmap))
        });
        if let Some(known) = known {
            return known.image.clone();
        }
        let photo = photos
            .iter()
            .find(|photo| Arc::ptr_eq(&photo.bitmap, bitmap));
        let image = photo.and_then(image_of_photo).or_else(|| image_of(bitmap));
        self.known.push(KnownPicture {
            bitmap: Arc::downgrade(bitmap),
            image: image.clone(),
        });
        image
    }

    pub(crate) fn forget_unused(&mut self) {
        self.known.retain(|known| known.bitmap.strong_count() > 0);
    }
}

fn image_of(bitmap: &Bitmap) -> Option<Image> {
    let bytes = (bitmap.width as usize)
        .checked_mul(bitmap.height as usize)?
        .checked_mul(CHANNELS)?;
    let is_whole = bytes > 0 && bitmap.rgba.len() == bytes;
    is_whole.then(|| Image::from_rgba8(bitmap.rgba.clone(), bitmap.width, bitmap.height))
}

fn image_of_photo(photo: &Photo) -> Option<Image> {
    let bytes = photo.jpeg.as_ref().as_ref();
    let mut decoder = JpegDecoder::new(Cursor::new(bytes)).ok()?;
    let is_usual = matches!(
        decoder.original_color_type(),
        ExtendedColorType::L8 | ExtendedColorType::Rgb8
    );
    let is_upright = decoder
        .orientation()
        .is_ok_and(|orientation| orientation == Orientation::NoTransforms);
    if !(is_usual && is_upright) {
        return None;
    }
    Image::from_jpeg(Data::from(photo.jpeg.clone()), false).ok()
}
