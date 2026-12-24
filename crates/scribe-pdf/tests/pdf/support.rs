use crate::reader::Reader;
use scribe_core::{CharOffset, Look};
use scribe_pdf::{Compression, Details, Document, Finished, Page, PageSize};
use scribe_scene::{Color, Frame, GlyphRun, Layer, Point, Rectangle};
use scribe_text::{LayoutStyle, Paint, ParagraphLayout, SpanStyle, StyledSpan, Typesetter};
use std::cell::RefCell;

pub const SHEET: Rectangle = Rectangle::new(100.0, 50.0, 400.0, 600.0);
pub const PAPER: PageSize = PageSize {
    width: 300.0,
    height: 450.0,
};
pub const INK: Color = Color::rgb(51, 102, 153);
pub const ORIGIN: Point = Point { x: 120.0, y: 80.0 };

thread_local! {
    static TYPESETTER: RefCell<Typesetter> = RefCell::new(Typesetter::with_bundled_fonts());
}

pub fn style() -> LayoutStyle {
    LayoutStyle {
        size: 20.0,
        ..LayoutStyle::default()
    }
}

pub fn lay_out(
    text: &str,
    style: &LayoutStyle,
    spans: &[StyledSpan],
    width: Option<f32>,
) -> ParagraphLayout {
    TYPESETTER.with_borrow_mut(|typesetter| typesetter.lay_out(text, style, spans, width))
}

pub fn runs_of(layout: &ParagraphLayout) -> Vec<GlyphRun> {
    let paint = Paint {
        text: INK,
        highlight: None,
    };
    let lines = layout.lines().iter().enumerate();
    lines
        .flat_map(|(index, line)| {
            let origin = Point {
                x: ORIGIN.x,
                y: ORIGIN.y + line.top,
            };
            layout.glyph_runs(index, origin, |_| paint)
        })
        .collect()
}

pub fn runs(text: &str) -> Vec<GlyphRun> {
    runs_of(&lay_out(text, &style(), &[], None))
}

pub fn looking(text: &str, look: Look) -> Vec<GlyphRun> {
    let span = StyledSpan {
        start: CharOffset(0),
        end: CharOffset(text.chars().count() as u32),
        style: SpanStyle {
            look,
            ..SpanStyle::default()
        },
    };
    runs_of(&lay_out(text, &style(), &[span], None))
}

pub fn frame_of(runs: Vec<GlyphRun>) -> Frame {
    let mut frame = Frame::new(12.5);
    frame.layer_mut(Layer::Text).glyphs = runs;
    frame
}

pub fn page(frame: &Frame) -> Page<'_> {
    Page {
        frame,
        area: SHEET,
        size: PAPER,
        photos: &[],
        links: &[],
    }
}

pub fn readable_document() -> Document {
    Document::with_compression(&Details::default(), Compression::Readable)
}

pub fn finished(page: &Page<'_>) -> Finished {
    let mut document = readable_document();
    document.add_page(page).unwrap();
    document.finish().unwrap()
}

pub fn read_frame(frame: &Frame) -> Reader {
    Reader::new(&finished(&page(frame)).bytes)
}

pub fn read_runs(runs: Vec<GlyphRun>) -> Reader {
    read_frame(&frame_of(runs))
}

pub fn read(text: &str) -> Reader {
    read_runs(runs(text))
}
