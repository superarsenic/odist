use parley::{
    Alignment, AlignmentOptions, FontContext, FontFamily, FontStyle, FontWeight, LayoutContext,
    LineHeight, PositionedLayoutItem, StyleProperty,
};
use scribe_scene::{Color, FontData, Frame, GlyphRun, Layer, PlacedGlyph, Point, Turn};
use std::sync::Arc;

pub struct Writer {
    fonts: FontContext,
    layouts: LayoutContext<()>,
}

#[derive(Clone, Copy)]
pub struct Look<'a> {
    pub family: &'a str,
    pub size: f32,
    pub line_height: f32,
    pub weight: FontWeight,
    pub style: FontStyle,
    pub alignment: Alignment,
    pub turn: Turn,
    pub color: Color,
}

pub struct Paragraph {
    pub runs: Vec<GlyphRun>,
    pub height: f32,
}

impl Paragraph {
    pub fn show(&self, frame: &mut Frame, origin: Point) {
        let runs = self.runs.iter().map(|run| GlyphRun {
            origin,
            ..run.clone()
        });
        frame.layer_mut(Layer::Text).glyphs.extend(runs);
    }
}

impl Writer {
    pub fn new() -> Self {
        Self {
            fonts: FontContext::new(),
            layouts: LayoutContext::new(),
        }
    }

    pub fn lay_out(&mut self, text: &str, look: &Look, width: f32) -> Paragraph {
        let mut builder = self
            .layouts
            .ranged_builder(&mut self.fonts, text, 1.0, false);
        builder.push_default(StyleProperty::FontFamily(FontFamily::from(look.family)));
        builder.push_default(StyleProperty::FontSize(look.size));
        builder.push_default(StyleProperty::FontWeight(look.weight));
        builder.push_default(StyleProperty::FontStyle(look.style));
        builder.push_default(StyleProperty::LineHeight(LineHeight::FontSizeRelative(
            look.line_height,
        )));
        let mut layout = builder.build(text);
        layout.set_alignment(look.alignment, AlignmentOptions::default());
        layout.break_all_lines(Some(width));
        let mut runs = Vec::new();
        for line in layout.lines() {
            for item in line.items() {
                let PositionedLayoutItem::GlyphRun(glyphs) = item else {
                    continue;
                };
                let run = glyphs.run();
                let synthesis = run.synthesis();
                runs.push(GlyphRun {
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
                    origin: Point::default(),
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
        Paragraph {
            runs,
            height: layout.height(),
        }
    }
}
