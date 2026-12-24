#![allow(clippy::unwrap_used)]

use gpui::{
    Bounds, DevicePixels, Font, FontId, FontMetrics, FontRun, GlyphId, HeadlessAppContext,
    LineLayout, NoopTextSystem, Pixels, PlatformTextSystem, RenderGlyphParams, Result, Size,
    TextRenderingMode, font,
};
use scribe_app::start::{FALLBACK_FONT, prepare};
use std::borrow::Cow;
use std::sync::{Arc, Mutex};

const REGULAR: FontId = FontId(1);
const BOLD: FontId = FontId(2);

#[derive(Default)]
struct ComputerWithoutFonts {
    added: Mutex<Vec<Cow<'static, [u8]>>>,
}

impl ComputerWithoutFonts {
    fn has(&self, name: &str) -> bool {
        let name: Vec<u8> = name.encode_utf16().flat_map(u16::to_be_bytes).collect();
        let holds_name = |file: &Cow<[u8]>| file.windows(name.len()).any(|part| part == name);
        self.added.lock().unwrap().iter().any(holds_name)
    }
}

impl PlatformTextSystem for ComputerWithoutFonts {
    fn add_fonts(&self, fonts: Vec<Cow<'static, [u8]>>) -> Result<()> {
        self.added.lock().unwrap().extend(fonts);
        Ok(())
    }

    fn all_font_names(&self) -> Vec<String> {
        Vec::new()
    }

    fn font_id(&self, wanted: &Font) -> Result<FontId> {
        let is_bold = wanted.weight == gpui::FontWeight::BOLD;
        let full_name = format!("{} Bold", wanted.family);
        if wanted.family != FALLBACK_FONT || !self.has(&wanted.family) {
            Err(std::io::Error::other(format!("no font called {}", wanted.family)).into())
        } else if is_bold && self.has(&full_name) {
            Ok(BOLD)
        } else {
            Ok(REGULAR)
        }
    }

    fn font_metrics(&self, font: FontId) -> FontMetrics {
        NoopTextSystem::new().font_metrics(font)
    }

    fn typographic_bounds(&self, font: FontId, glyph: GlyphId) -> Result<Bounds<f32>> {
        NoopTextSystem::new().typographic_bounds(font, glyph)
    }

    fn advance(&self, font: FontId, glyph: GlyphId) -> Result<Size<f32>> {
        NoopTextSystem::new().advance(font, glyph)
    }

    fn glyph_for_char(&self, font: FontId, character: char) -> Option<GlyphId> {
        NoopTextSystem::new().glyph_for_char(font, character)
    }

    fn glyph_raster_bounds(&self, glyph: &RenderGlyphParams) -> Result<Bounds<DevicePixels>> {
        NoopTextSystem::new().glyph_raster_bounds(glyph)
    }

    fn rasterize_glyph(
        &self,
        glyph: &RenderGlyphParams,
        bounds: Bounds<DevicePixels>,
    ) -> Result<(Size<DevicePixels>, Vec<u8>)> {
        NoopTextSystem::new().rasterize_glyph(glyph, bounds)
    }

    fn layout_line(&self, text: &str, size: Pixels, runs: &[FontRun]) -> LineLayout {
        NoopTextSystem::new().layout_line(text, size, runs)
    }

    fn recommended_rendering_mode(&self, font: FontId, size: Pixels) -> TextRenderingMode {
        NoopTextSystem::new().recommended_rendering_mode(font, size)
    }
}

#[test]
fn the_interface_has_text_on_a_computer_without_fonts() {
    let mut cx = HeadlessAppContext::new(Arc::new(ComputerWithoutFonts::default()));
    cx.update(prepare).unwrap();
    cx.update(|cx| {
        let fonts = cx.text_system();
        assert_eq!(fonts.resolve_font(&font("DejaVu Sans Mono")), REGULAR);
        assert_eq!(fonts.resolve_font(&font(FALLBACK_FONT)), REGULAR);
        assert_eq!(fonts.resolve_font(&font(FALLBACK_FONT).bold()), BOLD);
    });
}
