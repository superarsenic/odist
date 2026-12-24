use crate::{Color, Point, Turn};
use std::sync::Arc;

#[derive(Clone)]
pub struct FontData {
    pub key: u64,
    pub bytes: Arc<dyn AsRef<[u8]> + Send + Sync>,
    pub index: u32,
    pub coordinates: Arc<[i16]>,
    pub embolden: bool,
    pub slant_degrees: f32,
}

impl PartialEq for FontData {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
            && self.index == other.index
            && self.coordinates == other.coordinates
            && self.embolden == other.embolden
            && self.slant_degrees == other.slant_degrees
    }
}

impl std::fmt::Debug for FontData {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("FontData")
            .field("key", &self.key)
            .field("index", &self.index)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacedGlyph {
    pub glyph: u32,
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GlyphRun {
    pub font: FontData,
    pub size: f32,
    pub color: Color,
    pub origin: Point,
    pub turn: Turn,
    pub glyphs: Arc<[PlacedGlyph]>,
    pub text: Arc<str>,
    pub clusters: Arc<[u32]>,
}
