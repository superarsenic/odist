#![forbid(unsafe_code)]

use scribe_core::{CharOffset, Look};
use scribe_pdf::{
    Bookmark, Details, Document, Link, LinkTarget, PRINTED_LINES, PRINTED_TEXT, Page, PageSize,
    Place,
};
use scribe_scene::{
    Bitmap, Color, Fill, Frame, Layer, LinePattern, PatternedLine, Picture, Point, Rectangle, Turn,
};
use scribe_text::{LayoutStyle, Paint, SpanStyle, StyledSpan, TextAlignment, Typesetter};
use std::error::Error;
use std::sync::Arc;

const SHEET: Rectangle = Rectangle::new(0.0, 0.0, 793.7, 1122.5);
const A4: PageSize = PageSize {
    width: 595.2756,
    height: 841.8898,
};
const LEFT: f32 = 90.0;
const COLUMN: f32 = 600.0;
const LINES: [&str; 10] = [
    "Plain text with an office, a waffle and fine ligatures.",
    "Combining marks: cafe\u{301}, a\u{304}\u{301}, q\u{307}, and plain cafe again.",
    "Hebrew: שלום עולם, with points שָׁלוֹם, then latin.",
    "Arabic: السلام عليكم ورحمة الله, then latin.",
    "Emoji: 😀 👩‍🚀 🇫🇮 ❤️ and text.",
    "No\u{A0}break, soft\u{AD}hyphen, zero\u{200B}width.",
    "Кириллица и Ελληνικά, tiếng Việt.",
    "Bold and italic words",
    "Small Capitals and ALL capitals",
    "Fixed width: fn main() -> i32 { 0 != 1 }",
];

fn main() -> Result<(), Box<dyn Error>> {
    let path = std::env::args().nth(1).ok_or("name the file to write")?;
    let mut typesetter = Typesetter::with_bundled_fonts();
    let mut frame = Frame::new(4.0);
    let mut top = 80.0;
    for (index, text) in LINES.iter().enumerate() {
        let style = LayoutStyle {
            family: Arc::from(if index == 9 {
                "JetBrains Mono"
            } else {
                "Noto Serif"
            }),
            ..LayoutStyle::default()
        };
        let spans = match index {
            7 => vec![
                span(0, 4, Look::BOLD),
                span(9, 15, Look::ITALIC),
                span(16, 21, Look::BOLD | Look::ITALIC),
            ],
            8 => vec![span(0, 14, Look::SMALL_CAPS), span(19, 31, Look::ALL_CAPS)],
            _ => Vec::new(),
        };
        let at = Point { x: LEFT, y: top };
        top += write(&mut frame, &mut typesetter, text, &style, &spans, at) + 8.0;
    }
    let justified = LayoutStyle {
        alignment: TextAlignment::Justify,
        ..LayoutStyle::default()
    };
    let novel = scribe_text::synthetic_novel(120, 3).join(" ");
    let at = Point { x: LEFT, y: top };
    top += write(&mut frame, &mut typesetter, &novel, &justified, &[], at) + 20.0;

    let shading = Rectangle::new(LEFT, top, 200.0, 60.0);
    frame.layer_mut(Layer::Shading).fills.push(Fill {
        area: shading,
        color: Color::rgb(255, 240, 200),
    });
    for (row, pattern) in [
        LinePattern::Dashed,
        LinePattern::Dotted,
        LinePattern::Double,
    ]
    .into_iter()
    .enumerate()
    {
        frame.layer_mut(Layer::Borders).lines.push(PatternedLine {
            area: Rectangle::new(LEFT, top + 10.0 + 20.0 * row as f32, 200.0, 3.0),
            color: PRINTED_LINES,
            pattern,
        });
    }
    let bitmap = Arc::new(Bitmap {
        width: 2,
        height: 1,
        rgba: vec![220, 40, 40, 255, 40, 40, 220, 120],
    });
    for (index, turn) in [Turn::None, Turn::Up, Turn::Down].into_iter().enumerate() {
        let left = LEFT + 230.0 + 90.0 * index as f32;
        frame.layer_mut(Layer::Text).pictures.push(Picture {
            bitmap: bitmap.clone(),
            area: Rectangle::new(left, top, 80.0, 60.0),
            turn,
        });
    }
    top += 80.0;
    for (index, turn) in [Turn::Up, Turn::Down].into_iter().enumerate() {
        let layout = typesetter.lay_out("Turned office", &LayoutStyle::default(), &[], None);
        for slant in [0.0, 14.0] {
            for mut run in layout.glyph_runs(0, Point::default(), paint) {
                run.turn = turn;
                run.origin = Point {
                    x: LEFT + 60.0 + 80.0 * index as f32 + slant * 14.0,
                    y: if turn == Turn::Up { top + 130.0 } else { top },
                };
                run.font.slant_degrees = slant;
                run.font.embolden = slant > 0.0;
                frame.layer_mut(Layer::Text).glyphs.push(run);
            }
        }
    }
    let links = [
        Link {
            areas: vec![Rectangle::new(LEFT, 80.0, 100.0, 24.0)],
            target: LinkTarget::Address("https://example.org/ä".to_owned()),
        },
        Link {
            areas: vec![shading],
            target: LinkTarget::Place(place(1, 100.0)),
        },
    ];
    let mut document = Document::new(&Details {
        title: "Sample – Näyte".to_owned(),
        authors: vec!["One Author".to_owned(), "Another".to_owned()],
        language: Some("en".to_owned()),
        created: None,
    });
    for number in 0..2 {
        document.add_page(&Page {
            frame: &frame,
            area: SHEET,
            size: A4,
            photos: &[],
            links: if number == 0 { &links } else { &[] },
        })?;
    }
    for (title, level, page) in [("One", 1, 0), ("One and a half", 2, 0), ("Two", 1, 1)] {
        document.add_bookmark(Bookmark {
            title: title.to_owned(),
            level,
            place: place(page, 60.0),
        });
    }
    let finished = document.finish()?;
    println!("{} bytes, {:?}", finished.bytes.len(), finished.drawn_fonts);
    std::fs::write(path, finished.bytes)?;
    Ok(())
}

fn place(page: usize, points_from_top: f32) -> Place {
    Place {
        page,
        points_from_top,
    }
}

fn paint(_: u32) -> Paint {
    Paint {
        text: PRINTED_TEXT,
        highlight: Some(Color::rgb(255, 241, 118)),
    }
}

fn span(start: u32, end: u32, look: Look) -> StyledSpan {
    StyledSpan {
        start: CharOffset(start),
        end: CharOffset(end),
        style: SpanStyle {
            look,
            ..SpanStyle::default()
        },
    }
}

fn write(
    frame: &mut Frame,
    typesetter: &mut Typesetter,
    text: &str,
    style: &LayoutStyle,
    spans: &[StyledSpan],
    at: Point,
) -> f32 {
    let layout = typesetter.lay_out(text, style, spans, Some(COLUMN));
    for (index, line) in layout.lines().iter().enumerate() {
        let origin = Point {
            x: at.x,
            y: at.y + line.top,
        };
        let runs = layout.glyph_runs(index, origin, paint);
        frame.layer_mut(Layer::Text).glyphs.extend(runs);
    }
    layout.height()
}
