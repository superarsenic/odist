#![forbid(unsafe_code)]

mod canvas;
mod color;
mod device;
mod error;
mod glyph_cache;
mod painter;
mod pattern;
mod picture_cache;
mod rasterizer;

#[cfg(test)]
mod test_support;

#[cfg(test)]
mod window_tests;

pub use error::PaintError;
pub use painter::{FramePainter, PaintSummary};
