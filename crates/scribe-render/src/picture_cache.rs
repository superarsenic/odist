use crate::error::PaintError;
use crate::glyph_cache::{IDLE_FRAMES, image_from_bgra};
use gpui::RenderImage;
use image::{RgbaImage, imageops};
use scribe_scene::{Bitmap, Picture, Turn};
use std::collections::HashMap;
use std::sync::Arc;

const LARGEST_TEXTURE: u32 = 16_384;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct PictureKey {
    bitmap: usize,
    halvings: u32,
    turn: Turn,
}

struct Entry {
    _bitmap: Arc<Bitmap>,
    image: Arc<RenderImage>,
    last_used: u64,
}

#[derive(Default)]
pub struct PictureCache {
    entries: HashMap<PictureKey, Entry>,
    frame: u64,
}

impl PictureCache {
    pub fn get(
        &mut self,
        picture: &Picture,
        shown_width: u32,
        shown_height: u32,
    ) -> Result<Arc<RenderImage>, PaintError> {
        let bitmap = &picture.bitmap;
        let (across, down) = match picture.turn {
            Turn::None => (shown_width, shown_height),
            Turn::Up | Turn::Down => (shown_height, shown_width),
        };
        let key = PictureKey {
            bitmap: Arc::as_ptr(bitmap) as usize,
            halvings: halvings(bitmap, across, down),
            turn: picture.turn,
        };
        let frame = self.frame;
        if let Some(entry) = self.entries.get_mut(&key) {
            entry.last_used = frame;
            return Ok(entry.image.clone());
        }
        let image = convert(bitmap, key.halvings, key.turn).ok_or(PaintError::DamagedPicture {
            width: bitmap.width,
            height: bitmap.height,
            bytes: bitmap.rgba.len(),
        })?;
        self.entries.insert(
            key,
            Entry {
                _bitmap: bitmap.clone(),
                image: image.clone(),
                last_used: frame,
            },
        );
        Ok(image)
    }

    pub fn finish_frame(&mut self) {
        let frame = self.frame;
        self.entries
            .retain(|_, entry| frame - entry.last_used <= IDLE_FRAMES);
        self.frame += 1;
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

fn halvings(bitmap: &Bitmap, across: u32, down: u32) -> u32 {
    let mut count = 0;
    let (mut width, mut height) = (bitmap.width, bitmap.height);
    let still_large = |width: u32, height: u32| width / 2 >= across && height / 2 >= down;
    let too_large = |width: u32, height: u32| width.max(height) > LARGEST_TEXTURE;
    while width.min(height) > 1 && (still_large(width, height) || too_large(width, height)) {
        width /= 2;
        height /= 2;
        count += 1;
    }
    count
}

fn convert(bitmap: &Bitmap, halvings: u32, turn: Turn) -> Option<Arc<RenderImage>> {
    if bitmap.width == 0 || bitmap.height == 0 {
        return None;
    }
    let mut pixels = RgbaImage::from_raw(bitmap.width, bitmap.height, bitmap.rgba.clone())?;
    for _ in 0..halvings {
        pixels = halve(&pixels);
    }
    let turned = match turn {
        Turn::None => pixels,
        Turn::Up => imageops::rotate270(&pixels),
        Turn::Down => imageops::rotate90(&pixels),
    };
    let (width, height) = turned.dimensions();
    let mut bytes = turned.into_raw();
    for pixel in bytes.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    image_from_bgra(width, height, bytes)
}

fn halve(source: &RgbaImage) -> RgbaImage {
    RgbaImage::from_fn(source.width() / 2, source.height() / 2, |x, y| {
        let corners = [(0, 0), (1, 0), (0, 1), (1, 1)]
            .map(|(right, below)| source.get_pixel(x * 2 + right, y * 2 + below).0);
        average(corners).into()
    })
}

fn average(corners: [[u8; 4]; 4]) -> [u8; 4] {
    let opacity: u32 = corners.iter().map(|corner| u32::from(corner[3])).sum();
    if opacity == 0 {
        return [0; 4];
    }
    std::array::from_fn(|channel| {
        if channel == 3 {
            return ((opacity + 2) / 4) as u8;
        }
        let weighted: u32 = corners
            .iter()
            .map(|corner| u32::from(corner[channel]) * u32::from(corner[3]))
            .sum();
        ((weighted + opacity / 2) / opacity) as u8
    })
}

#[cfg(test)]
mod tests {
    use super::{PictureCache, average, halvings};
    use crate::error::PaintError;
    use crate::glyph_cache::IDLE_FRAMES;
    use scribe_scene::{Bitmap, Picture, Rectangle, Turn};
    use std::sync::Arc;

    const RED: [u8; 4] = [255, 0, 0, 255];
    const GREEN: [u8; 4] = [0, 255, 0, 255];
    const RED_AS_BGRA: [u8; 4] = [0, 0, 255, 255];
    const GREEN_AS_BGRA: [u8; 4] = [0, 255, 0, 255];

    fn picture(width: u32, height: u32, pixels: &[[u8; 4]], turn: Turn) -> Picture {
        Picture {
            bitmap: Arc::new(Bitmap {
                width,
                height,
                rgba: pixels.concat(),
            }),
            area: Rectangle::default(),
            turn,
        }
    }

    #[test]
    fn pictures_turn_with_their_text() {
        let mut cache = PictureCache::default();
        let mut turned = |turn| {
            let picture = picture(2, 1, &[RED, GREEN], turn);
            let image = cache.get(&picture, 2, 2).unwrap();
            image.as_bytes(0).unwrap().to_vec()
        };
        assert_eq!(turned(Turn::None), [RED_AS_BGRA, GREEN_AS_BGRA].concat());
        assert_eq!(turned(Turn::Up), [GREEN_AS_BGRA, RED_AS_BGRA].concat());
        assert_eq!(turned(Turn::Down), [RED_AS_BGRA, GREEN_AS_BGRA].concat());
    }

    #[test]
    fn a_photo_shown_small_is_made_smaller_first() {
        let bitmap = Bitmap {
            width: 4000,
            height: 3000,
            rgba: Vec::new(),
        };
        assert_eq!(halvings(&bitmap, 4000, 3000), 0);
        assert_eq!(halvings(&bitmap, 2001, 1501), 0);
        assert_eq!(halvings(&bitmap, 500, 375), 3);
        let huge = Bitmap {
            width: 40_000,
            ..bitmap
        };
        assert_eq!(halvings(&huge, 40_000, 3000), 2);
    }

    #[test]
    fn transparent_pixels_do_not_darken_an_edge() {
        let clear = [0; 4];
        assert_eq!(average([RED, RED, clear, clear]), [255, 0, 0, 128]);
        assert_eq!(average([clear; 4]), clear);
    }

    #[test]
    fn a_picture_with_missing_bytes_is_an_error() {
        let mut cache = PictureCache::default();
        let damaged = picture(2, 2, &[RED], Turn::None);
        assert!(matches!(
            cache.get(&damaged, 2, 2),
            Err(PaintError::DamagedPicture { bytes: 4, .. })
        ));
    }

    #[test]
    fn pictures_are_kept_while_shown_and_dropped_later() {
        let mut cache = PictureCache::default();
        let shown = picture(1, 1, &[RED], Turn::None);
        let first = cache.get(&shown, 1, 1).unwrap();
        cache.finish_frame();
        assert_eq!(cache.get(&shown, 1, 1).unwrap().id, first.id);
        for _ in 0..=IDLE_FRAMES {
            cache.finish_frame();
        }
        assert_eq!(cache.len(), 1);
        cache.finish_frame();
        assert_eq!(cache.len(), 0);
    }
}
