use crate::color::channel;
use crate::device::{DevicePoint, DeviceRectangle, Quarter};
use crate::rasterizer::{GlyphPixels, GlyphRequest, Rasterized, Rasterizer};
use gpui::RenderImage;
use image::{Frame, RgbaImage};
use scribe_scene::{Color, FontData, GlyphRun, Turn};
use std::collections::HashMap;
use std::sync::Arc;

pub const IDLE_FRAMES: u64 = 60;
pub const MOST_IDLE_IMAGES: usize = 4096;

#[derive(Clone, PartialEq, Eq, Hash)]
struct FontIdentity {
    key: u64,
    index: u32,
    coordinates: Arc<[i16]>,
    embolden: bool,
    slant: u32,
}

impl FontIdentity {
    fn new(font: &FontData) -> Self {
        Self {
            key: font.key,
            index: font.index,
            coordinates: font.coordinates.clone(),
            embolden: font.embolden,
            slant: font.slant_degrees.to_bits(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct FontNumber(u32);

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct GlyphKey {
    font: FontNumber,
    glyph: u32,
    size: u32,
    quarter: Quarter,
    turn: Turn,
    color: [u8; 4],
}

#[derive(Clone, Debug)]
pub struct GlyphImage {
    placement: DeviceRectangle,
    pub image: Arc<RenderImage>,
}

impl GlyphImage {
    fn new(pixels: GlyphPixels) -> Option<Self> {
        let placement = pixels.area_at(DevicePoint::default());
        let image = image_from_bgra(pixels.width, pixels.height, pixels.bgra)?;
        Some(Self { placement, image })
    }

    pub fn area_at(&self, pen: DevicePoint) -> DeviceRectangle {
        DeviceRectangle {
            x: pen.x + self.placement.x,
            y: pen.y + self.placement.y,
            ..self.placement
        }
    }
}

pub fn image_from_bgra(width: u32, height: u32, bgra: Vec<u8>) -> Option<Arc<RenderImage>> {
    let pixels = RgbaImage::from_raw(width, height, bgra)?;
    Some(Arc::new(RenderImage::new(vec![Frame::new(pixels)])))
}

#[derive(Clone, Debug)]
pub enum CachedGlyph {
    Image(GlyphImage),
    Frame(GlyphImage),
    Blank,
    Missing,
}

struct Entry {
    glyph: CachedGlyph,
    last_used: u64,
}

pub struct GlyphCache {
    rasterizer: Rasterizer,
    fonts: HashMap<FontIdentity, FontNumber>,
    entries: HashMap<GlyphKey, Entry>,
    frame: u64,
    made: usize,
}

pub struct RunGlyphs<'cache, 'run> {
    cache: &'cache mut GlyphCache,
    font: &'run FontData,
    number: FontNumber,
    size: f32,
    turn: Turn,
    color: Color,
}

impl GlyphCache {
    pub fn new() -> Self {
        Self {
            rasterizer: Rasterizer::new(),
            fonts: HashMap::new(),
            entries: HashMap::new(),
            frame: 0,
            made: 0,
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn made(&self) -> usize {
        self.made
    }

    pub fn run<'cache, 'run>(
        &'cache mut self,
        run: &'run GlyphRun,
        size: f32,
    ) -> RunGlyphs<'cache, 'run> {
        let next = FontNumber(self.fonts.len() as u32);
        let number = *self
            .fonts
            .entry(FontIdentity::new(&run.font))
            .or_insert(next);
        RunGlyphs {
            cache: self,
            font: &run.font,
            number,
            size,
            turn: run.turn,
            color: run.color,
        }
    }

    pub fn finish_frame(&mut self) {
        let frame = self.frame;
        let idle = self
            .entries
            .values()
            .filter(|entry| entry.last_used != frame)
            .count();
        let patience = if idle > MOST_IDLE_IMAGES {
            0
        } else {
            IDLE_FRAMES
        };
        self.entries
            .retain(|_, entry| frame - entry.last_used <= patience);
        self.frame += 1;
    }
}

impl RunGlyphs<'_, '_> {
    pub fn get(&mut self, glyph: u32, quarter: Quarter) -> &CachedGlyph {
        let color = self.color;
        let key = GlyphKey {
            font: self.number,
            glyph,
            size: self.size.to_bits(),
            quarter,
            turn: self.turn,
            color: [color.red, color.green, color.blue, color.alpha].map(channel),
        };
        let GlyphCache {
            rasterizer,
            entries,
            frame,
            made,
            ..
        } = &mut *self.cache;
        let entry = entries.entry(key).or_insert_with(|| {
            *made += 1;
            let rasterized = rasterizer.rasterize(&GlyphRequest {
                font: self.font,
                glyph,
                size: self.size,
                quarter,
                turn: self.turn,
                color,
            });
            Entry {
                glyph: into_cached(rasterized),
                last_used: *frame,
            }
        });
        entry.last_used = *frame;
        &entry.glyph
    }
}

fn into_cached(rasterized: Rasterized) -> CachedGlyph {
    match rasterized {
        Rasterized::Pixels(pixels) => {
            GlyphImage::new(pixels).map_or(CachedGlyph::Missing, CachedGlyph::Image)
        }
        Rasterized::Frame(pixels) => {
            GlyphImage::new(pixels).map_or(CachedGlyph::Missing, CachedGlyph::Frame)
        }
        Rasterized::Blank => CachedGlyph::Blank,
        Rasterized::Missing => CachedGlyph::Missing,
    }
}

#[cfg(test)]
mod tests {
    use super::{CachedGlyph, GlyphCache, IDLE_FRAMES, MOST_IDLE_IMAGES};
    use crate::device::Quarter;
    use crate::test_support::font::{BLOCK, outline_font};
    use crate::test_support::scene::run_of;
    use gpui::ImageId;
    use scribe_scene::{Color, FontData, GlyphRun, Turn};

    fn image(cache: &mut GlyphCache, run: &GlyphRun, size: f32) -> ImageId {
        match cache.run(run, size).get(BLOCK, Quarter::default()) {
            CachedGlyph::Image(glyph) => glyph.image.id,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_same_glyph_is_made_only_once() {
        let mut cache = GlyphCache::new();
        let run = run_of(outline_font(), &[BLOCK]);
        let first = image(&mut cache, &run, 10.0);
        cache.finish_frame();
        assert_eq!(image(&mut cache, &run, 10.0), first);
        assert_eq!(cache.made(), 1);
    }

    #[test]
    fn everything_that_changes_the_look_gets_its_own_image() {
        let mut cache = GlyphCache::new();
        let run = run_of(outline_font(), &[BLOCK]);
        let changed_font = |font| GlyphRun {
            font,
            ..run.clone()
        };
        let runs = [
            run.clone(),
            GlyphRun {
                color: Color::rgb(1, 2, 3),
                ..run.clone()
            },
            GlyphRun {
                turn: Turn::Up,
                ..run.clone()
            },
            changed_font(FontData {
                embolden: true,
                ..outline_font()
            }),
            changed_font(FontData {
                slant_degrees: 14.0,
                ..outline_font()
            }),
            changed_font(FontData {
                coordinates: [1].into(),
                ..outline_font()
            }),
            changed_font(FontData {
                key: 99,
                ..outline_font()
            }),
        ];
        for run in &runs {
            image(&mut cache, run, 10.0);
        }
        image(&mut cache, &run, 12.5);
        assert_eq!(cache.made(), runs.len() + 1);
    }

    #[test]
    fn images_disappear_when_they_stay_unused() {
        let mut cache = GlyphCache::new();
        let run = run_of(outline_font(), &[BLOCK]);
        image(&mut cache, &run, 10.0);
        for _ in 0..=IDLE_FRAMES {
            image(&mut cache, &run, 20.0);
            cache.finish_frame();
        }
        assert_eq!(cache.len(), 2);
        image(&mut cache, &run, 20.0);
        cache.finish_frame();
        assert_eq!(cache.len(), 1);
    }

    #[test]
    fn zooming_does_not_pile_up_images() {
        let mut cache = GlyphCache::new();
        let run = run_of(outline_font(), &[BLOCK]);
        for step in 0..=MOST_IDLE_IMAGES {
            image(&mut cache, &run, 1.0 + step as f32 / 1000.0);
        }
        cache.finish_frame();
        image(&mut cache, &run, 50.0);
        cache.finish_frame();
        assert_eq!(cache.len(), 1);
    }
}
