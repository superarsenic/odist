use gpui::{
    AppContext, Bounds, Context, IntoElement, Render, Styled, TaskExt, Window, WindowBounds,
    WindowOptions, canvas, px, size,
};
use parley::{
    Alignment, AlignmentOptions, FontContext, FontFamily, FontStyle, FontWeight, LayoutContext,
    LineHeight, PositionedLayoutItem, StyleProperty,
};
use scribe_render::FramePainter;
use scribe_scene::{
    Color, Fill, FontData, Frame, GlyphRun, Layer, LinePattern, PatternedLine, PlacedGlyph, Point,
    Rectangle, Turn,
};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

const INK: Color = Color::rgb(35, 35, 40);
const PAPER: Color = Color::rgb(253, 252, 248);
const DESK: Color = Color::rgb(208, 208, 212);
const SELECTION: Color = Color::rgb(60, 130, 246);
const ACCENT: Color = Color::rgb(160, 40, 60);
const WINDOW_WIDTH: f32 = 900.0;
const WINDOW_HEIGHT: f32 = 700.0;
const TEXT_WIDTH: f32 = 700.0;
const SETTLING_TIME: Duration = Duration::from_millis(500);

const PARAGRAPHS: [&str; 5] = [
    "Long ago the river ran straight through the city, and the bridge keepers were paid in salt. \
     “Efficient office staff,” they said, “ought to fly.” Nobody remembers why the flood came: \
     only that it came at night, quietly, and that 1,234 lanterns went out — one after another.",
    "Съешь же ещё этих мягких французских булок, да выпей чаю. Ξεσκεπάζω την ψυχοφθόρα βδελυγμία. \
     Příliš žluťoučký kůň úpěl ďábelské ódy; Zażółć gęślą jaźń; İstanbul’da ılık bir gün.",
    "هذا نص عربي طويل بما يكفي ليظهر كيف تتصل الحروف وكيف تنكسر السطور من اليمين إلى اليسار. זה טקסט בעברית.",
    "吾輩は猫である。名前はまだ無い。どこで生れたかとんと見当がつかぬ。 我能吞下玻璃而不伤身体。",
    "Colour emoji: 😀 🐉 🎲 🗡️ 🏰 👩‍🚀 👨‍👩‍👧‍👦 🇫🇮 🏴‍☠️ ❤️ 👍🏽 and text after them.",
];

struct Writer {
    fonts: FontContext,
    layouts: LayoutContext<()>,
}

struct Look<'a> {
    family: &'a str,
    size: f32,
    weight: FontWeight,
    style: FontStyle,
    alignment: Alignment,
    turn: Turn,
    color: Color,
}

const BODY: Look<'static> = Look {
    family: "Georgia, serif",
    size: 15.0,
    weight: FontWeight::NORMAL,
    style: FontStyle::Normal,
    alignment: Alignment::Justify,
    turn: Turn::None,
    color: INK,
};

impl Writer {
    fn write(
        &mut self,
        frame: &mut Frame,
        text: &str,
        look: &Look,
        origin: Point,
        width: f32,
    ) -> f32 {
        let mut builder = self
            .layouts
            .ranged_builder(&mut self.fonts, text, 1.0, false);
        builder.push_default(StyleProperty::FontFamily(FontFamily::from(look.family)));
        builder.push_default(StyleProperty::FontSize(look.size));
        builder.push_default(StyleProperty::FontWeight(look.weight));
        builder.push_default(StyleProperty::FontStyle(look.style));
        builder.push_default(StyleProperty::LineHeight(LineHeight::FontSizeRelative(1.5)));
        let mut layout = builder.build(text);
        layout.set_alignment(look.alignment, AlignmentOptions::default());
        layout.break_all_lines(Some(width));
        for line in layout.lines() {
            for item in line.items() {
                let PositionedLayoutItem::GlyphRun(glyphs) = item else {
                    continue;
                };
                let run = glyphs.run();
                let synthesis = run.synthesis();
                frame.layer_mut(Layer::Text).glyphs.push(GlyphRun {
                    font: FontData {
                        key: run.font().data.id(),
                        bytes: Arc::new(run.font().data.clone()),
                        index: run.font().index,
                        coordinates: run
                            .normalized_coords()
                            .iter()
                            .map(|coordinate| coordinate.to_bits())
                            .collect(),
                        embolden: synthesis.embolden(),
                        slant_degrees: synthesis.skew().unwrap_or_default(),
                    },
                    size: run.font_size(),
                    color: look.color,
                    origin,
                    turn: look.turn,
                    glyphs: glyphs
                        .positioned_glyphs()
                        .map(|glyph| PlacedGlyph {
                            glyph: glyph.id,
                            x: glyph.x,
                            y: glyph.y,
                        })
                        .collect(),
                    text: "".into(),
                    clusters: [].into(),
                });
            }
        }
        layout.height()
    }
}

fn fill(frame: &mut Frame, layer: Layer, area: Rectangle, color: Color) {
    frame.layer_mut(layer).fills.push(Fill { area, color });
}

fn page(scale: f32) -> Frame {
    let mut writer = Writer {
        fonts: FontContext::new(),
        layouts: LayoutContext::new(),
    };
    let mut frame = Frame::new(scale);
    let whole = Rectangle::new(0.0, 0.0, WINDOW_WIDTH, WINDOW_HEIGHT);
    fill(&mut frame, Layer::Sheets, whole, DESK);
    let sheet = Rectangle::new(40.0, 20.0, 820.0, 1000.0);
    fill(&mut frame, Layer::Sheets, sheet, PAPER);
    let left = 100.0;
    let mut top = 44.0;
    let mut write = |frame: &mut Frame, text: &str, look: Look, gap: f32| {
        let origin = Point { x: left, y: top };
        top += writer.write(frame, text, &look, origin, TEXT_WIDTH) + gap;
        top
    };
    let title = Look {
        size: 30.0,
        weight: FontWeight::BOLD,
        alignment: Alignment::Start,
        color: ACCENT,
        ..BODY
    };
    let below = write(&mut frame, "The Bridge of Salt", title, 6.0);
    let selected = Rectangle::new(left + 60.0, below, 300.0, 22.5);
    let selection = SELECTION.with_alpha(0.3);
    fill(&mut frame, Layer::Selection, selected, selection);
    for text in PARAGRAPHS {
        write(&mut frame, text, BODY, 8.0);
    }
    for size in [8.0, 10.0, 12.0] {
        let look = Look {
            family: "Segoe UI, sans-serif",
            size,
            ..BODY
        };
        let text =
            "Small text shows first whether letters are sharp: Illinois, minimum, 0123456789 😀";
        write(&mut frame, text, look, 0.0);
    }
    let made_up = Look {
        family: "Lucida Console, Yu Gothic, sans-serif",
        weight: FontWeight::BOLD,
        style: FontStyle::Italic,
        ..BODY
    };
    let below = write(&mut frame, "Bold and italic 太い斜め", made_up, 10.0);
    borders(&mut frame, below);
    for (turn, x, y) in [(Turn::Up, 62.0, 420.0), (Turn::Down, 842.0, 150.0)] {
        let look = Look {
            turn,
            alignment: Alignment::Start,
            ..BODY
        };
        let text = "Turned text, نص, 😀🎲";
        writer.write(&mut frame, text, &look, Point { x, y }, TEXT_WIDTH);
    }
    frame
}

fn borders(frame: &mut Frame, top: f32) {
    let patterns = [
        LinePattern::Dashed,
        LinePattern::Dotted,
        LinePattern::Double,
    ];
    for (index, thickness) in [1.0, 2.0, 3.0].into_iter().enumerate() {
        for (column, pattern) in patterns.into_iter().enumerate() {
            let x = 100.0 + column as f32 * 240.0;
            let y = top + index as f32 * 8.0;
            frame.layer_mut(Layer::Borders).lines.push(PatternedLine {
                area: Rectangle::new(x, y, 220.0, thickness),
                color: INK,
                pattern,
            });
        }
    }
}

struct Page {
    frame: Rc<Frame>,
    painter: Rc<RefCell<FramePainter>>,
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let frame = self.frame.clone();
        let painter = self.painter.clone();
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| match painter.borrow_mut().paint(
                &frame,
                bounds.origin,
                window,
            ) {
                Ok(summary) => println!("{summary:?}"),
                Err(error) => eprintln!("{error}"),
            },
        )
        .size_full()
    }
}

fn has_text(frame: &Frame) -> bool {
    let glyphs = &frame.layer(Layer::Text).glyphs;
    glyphs.iter().any(|run| !run.glyphs.is_empty())
}

struct Wishes {
    scale: Option<f32>,
    picture: Option<PathBuf>,
}

fn wishes() -> Wishes {
    let mut arguments = std::env::args().skip(1);
    Wishes {
        scale: arguments.next().and_then(|scale| scale.parse().ok()),
        picture: arguments.next().map(PathBuf::from),
    }
}

fn main() {
    let Wishes { scale, picture } = wishes();
    gpui_platform::application().run(move |cx| {
        let zoom = scale.unwrap_or(1.0);
        let extent = size(px(WINDOW_WIDTH * zoom), px(WINDOW_HEIGHT * zoom));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, extent, cx))),
            focus: picture.is_none(),
            ..Default::default()
        };
        let window = cx.open_window(options, move |window, cx| {
            println!("display scale {}", window.scale_factor());
            let frame = page(scale.unwrap_or_else(|| window.scale_factor()));
            if !has_text(&frame) {
                eprintln!("This page uses the fonts of the system, and none were found.");
            }
            cx.new(|_| Page {
                frame: Rc::new(frame),
                painter: Rc::default(),
            })
        });
        let Some(path) = picture else {
            window.detach_and_log_err(cx);
            return;
        };
        cx.spawn(async move |cx| {
            cx.background_executor().timer(SETTLING_TIME).await;
            let saved = match window.await {
                Ok(window) => cx.update_window(window.into(), |_, window, cx| {
                    window.draw(cx).clear(cx);
                    window.render_to_image()?.save(&path)?;
                    Ok(())
                }),
                Err(error) => Err(error),
            };
            if let Err(error) = saved.flatten() {
                eprintln!("{error}");
            }
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
}
