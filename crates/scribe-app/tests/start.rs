#![allow(clippy::unwrap_used)]

use gpui::{
    Bounds, DevicePixels, Font, FontId, FontMetrics, FontRun, GlyphId, HeadlessAppContext,
    LineLayout, NoopTextSystem, Pixels, PlatformTextSystem, RenderGlyphParams, Result, Size,
    TextRenderingMode, font,
};
use scribe_app::start::{FALLBACK_FONT, give_up, prepare, run};
use std::borrow::Cow;
use std::process::{Command, ExitCode, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const REGULAR: FontId = FontId(1);
const BOLD: FontId = FontId(2);

const IS_CHILD: &str = "SCRIBE_START_IS_CHILD";
const CHILD: &str = "gives_up_as_a_child";
const PATIENCE: Duration = Duration::from_secs(60);
const PAUSE_BETWEEN_LOOKS: Duration = Duration::from_millis(20);

fn end_of(program: &mut Command) -> Output {
    let mut child = program
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let start = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if start.elapsed() > PATIENCE {
            child.kill().unwrap();
            let output = child.wait_with_output().unwrap();
            panic!("the program did not end: {output:?}");
        }
        std::thread::sleep(PAUSE_BETWEEN_LOOKS);
    }
    child.wait_with_output().unwrap()
}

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

#[test]
fn gives_up_as_a_child() {
    if std::env::var_os(IS_CHILD).is_some() {
        let end = run(gpui_platform::headless(), |cx| give_up("no paper", cx));
        assert_eq!(end, ExitCode::FAILURE);
    }
}

#[test]
fn giving_up_before_the_first_window_ends_the_program() {
    let end = end_of(
        Command::new(std::env::current_exe().unwrap())
            .args([CHILD, "--exact", "--nocapture"])
            .env(IS_CHILD, "yes"),
    );
    assert!(end.status.success(), "{end:?}");
}

#[cfg(target_os = "linux")]
#[test]
fn the_program_says_that_it_needs_a_desktop_and_ends() {
    for empty_or_missing in [None, Some("")] {
        let mut program = Command::new(env!("CARGO_BIN_EXE_scribe-app"));
        for name in ["WAYLAND_DISPLAY", "DISPLAY"] {
            match empty_or_missing {
                Some(empty) => program.env(name, empty),
                None => program.env_remove(name),
            };
        }
        let end = end_of(&mut program);
        let said = String::from_utf8_lossy(&end.stderr);
        assert_eq!(end.status.code(), Some(1), "{end:?}");
        assert!(said.contains("scribe needs a graphical desktop"), "{said}");
    }
}
