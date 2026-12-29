#![allow(dead_code, clippy::unwrap_used)]

pub mod notes;
pub mod tables;

use odist_core::{
    CharOffset, Content, Document, DocumentParts, Id, InlineObject, MarkRun, Marks, Node, NodeKind,
    Position, StyleSheet, Text,
};
use odist_layout::{
    Caret, DocumentLayout, FrameRequest, LineNumbers, Overlays, Palette, Pool, Sheet, Wake,
};
use odist_scene::{Color, Frame, Point};
use odist_text::{Typesetter, synthetic_novel};
use std::cell::RefCell;
use std::sync::Arc;

pub const WIDTH: f32 = 600.0;
pub const VIEW: f32 = 700.0;
pub const ASSET: &str = "a picture";
pub const ORIGIN: Point = Point { x: 100.0, y: 20.0 };
pub const TOP_MARGIN: f32 = 48.0;

pub const PALETTE: Palette = Palette {
    page: Color::WHITE,
    text: Color::BLACK,
    caret: Color::rgb(200, 0, 0),
    selection: Color::rgb(180, 200, 255),
    matches: Color::rgb(255, 230, 120),
    unknown_words: Color::rgb(210, 40, 40),
    line_numbers: Color::rgb(120, 120, 120),
};

thread_local! {
    static TYPESETTER: RefCell<Typesetter> = RefCell::new(Typesetter::with_bundled_fonts());
}

#[derive(Default)]
pub struct InOrder;

impl Pool for InOrder {
    fn run(&self, job: Box<dyn FnOnce() + Send>) {
        job();
    }
}

#[derive(Default)]
pub struct Waiting(RefCell<Vec<Box<dyn FnOnce() + Send>>>);

impl Pool for Waiting {
    fn run(&self, job: Box<dyn FnOnce() + Send>) {
        self.0.borrow_mut().push(job);
    }
}

impl Waiting {
    pub fn len(&self) -> usize {
        self.0.borrow().len()
    }

    pub fn finish(&self) {
        let jobs = self.0.take();
        jobs.into_iter().for_each(|job| job());
    }
}

pub fn no_wake() -> Wake {
    Arc::new(|| {})
}

pub fn document_of(nodes: Vec<Node>) -> Document {
    Document::from_parts(DocumentParts::in_order(Id::generate(), nodes)).unwrap()
}

pub fn plain(text: &str) -> Node {
    Node::paragraph(Text::plain(text))
}

pub fn with(node: Node, name: &str, value: impl Into<serde_json::Value>) -> Node {
    Node {
        attributes: node.attributes.with(name, Some(value.into())),
        ..node
    }
}

pub fn picture((width, height): (u32, u32)) -> Node {
    let node = Node::new(NodeKind::Image, Content::Leaf);
    let node = with(node, "asset", ASSET);
    with(with(node, "pixelWidth", width), "pixelHeight", height)
}

pub fn picture_mark((width, height): (u32, u32), more: &[(&str, serde_json::Value)]) -> Marks {
    let mut data = serde_json::json!({
        "asset": ASSET, "pixelWidth": width, "pixelHeight": height,
    });
    for (name, value) in more {
        data[*name] = value.clone();
    }
    Marks {
        object: Some(Arc::new(InlineObject {
            kind: "odist.core/image".into(),
            data,
        })),
        ..Marks::default()
    }
}

pub fn text_of(parts: &[(&str, Marks)]) -> Text {
    let runs = parts.iter().map(|(text, marks)| MarkRun {
        length: u32::try_from(text.chars().count()).unwrap(),
        marks: marks.clone(),
    });
    let text: String = parts.iter().map(|(text, _)| *text).collect();
    Text::from_runs(&text, runs.collect()).unwrap()
}

pub fn chapter(words: usize) -> Document {
    document_of(
        synthetic_novel(words, 11)
            .iter()
            .map(|text| plain(text))
            .collect(),
    )
}

pub fn typesetter() -> Typesetter {
    TYPESETTER.with_borrow(Clone::clone)
}

pub fn lay_out(document: &Document) -> DocumentLayout {
    lay_out_on(document, Sheet::endless(WIDTH))
}

pub fn lay_out_on(document: &Document, sheet: Sheet) -> DocumentLayout {
    DocumentLayout::new(
        document.clone(),
        StyleSheet::default().resolved().clone(),
        sheet,
        VIEW,
        typesetter(),
    )
}

pub fn lay_out_all(document: &Document) -> DocumentLayout {
    let mut layout = lay_out(document);
    finish(&mut layout);
    layout
}

pub fn finish(layout: &mut DocumentLayout) {
    layout.continue_in_background(&InOrder, &no_wake());
    layout.take_finished();
    assert!(layout.is_finished());
}

pub fn at(document: &Document, block: usize, offset: u32) -> Position {
    Position::new(document.block_at(block).unwrap().id, offset)
}

pub fn frame_with(layout: &DocumentLayout, overlays: Overlays<'_>, scale: f32) -> Frame {
    layout.frame(&FrameRequest {
        origin: ORIGIN,
        scale,
        palette: &PALETTE,
        overlays,
    })
}

pub fn frame(layout: &DocumentLayout) -> Frame {
    frame_with(layout, Overlays::default(), 1.0)
}

pub const NUMBERS: LineNumbers = LineNumbers {
    caret: Position {
        node: Id::NIL,
        offset: CharOffset(0),
    },
    counts_from_caret: false,
    paragraph_bars: true,
    color: Color::rgb(140, 140, 140),
    current: Color::rgb(20, 20, 20),
    zoom: 1.0,
};

pub fn numbers_at(layout: &DocumentLayout, scale: f32, numbers: &LineNumbers) -> Frame {
    let mut frame = Frame::new(scale);
    let request = FrameRequest {
        origin: ORIGIN,
        scale,
        palette: &PALETTE,
        overlays: Overlays::default(),
    };
    layout.draw_line_numbers(&mut frame, &request, numbers);
    frame
}

pub fn caret_at(position: Position) -> Overlays<'static> {
    Overlays {
        caret: Some(Caret {
            position,
            shape: odist_layout::CaretShape::Bar,
            thickness: 2.0,
        }),
        ..Overlays::default()
    }
}

pub fn assert_near(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{actual} is not within {tolerance} of {expected}"
    );
}
