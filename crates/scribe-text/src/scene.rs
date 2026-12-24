use crate::layout::{ParagraphLayout, Stroke, TextRun};
use scribe_scene::{Color, Fill, GlyphRun, Point, Rectangle, Turn};

const THINNEST_LINE: f32 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paint {
    pub text: Color,
    pub highlight: Option<Color>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LineDecorations {
    pub highlights: Vec<Fill>,
    pub strokes: Vec<Fill>,
}

impl ParagraphLayout {
    pub fn glyph_runs(
        &self,
        line: usize,
        line_origin: Point,
        paint_of: impl Fn(u32) -> Paint,
    ) -> Vec<GlyphRun> {
        let line = &self.lines[line];
        let baseline = line_origin.y + line.baseline - line.top;
        line.runs
            .iter()
            .filter(|run| !run.glyphs.is_empty())
            .map(|run| GlyphRun {
                font: run.font.clone(),
                size: run.size,
                color: paint_of(run.paint).text,
                origin: Point {
                    x: line_origin.x + run.x,
                    y: baseline,
                },
                turn: Turn::None,
                glyphs: run.glyphs.clone(),
                text: run.text.clone(),
                clusters: run.clusters.clone(),
            })
            .collect()
    }

    pub fn decorations(
        &self,
        line: usize,
        line_origin: Point,
        paint_of: impl Fn(u32) -> Paint,
    ) -> LineDecorations {
        let line = &self.lines[line];
        let baseline = line_origin.y + line.baseline - line.top;
        let mut decorations = LineDecorations::default();
        for run in line.runs.iter().filter(|run| run.width > 0.0) {
            let paint = paint_of(run.paint);
            let highlighted = paint.highlight.zip(self.inside_column(run.x, run.right()));
            if let Some((color, (left, right))) = highlighted {
                let area = Rectangle::new(
                    line_origin.x + left,
                    line_origin.y,
                    right - left,
                    line.height,
                );
                add(&mut decorations.highlights, Fill { area, color });
            }
            for stroke in [run.underline, run.strikethrough].into_iter().flatten() {
                let area = stroke_area(run, stroke, line_origin.x, baseline);
                let color = paint.text;
                add(&mut decorations.strokes, Fill { area, color });
            }
        }
        decorations
    }
}

fn stroke_area(run: &TextRun, stroke: Stroke, left: f32, baseline: f32) -> Rectangle {
    Rectangle::new(
        left + run.x,
        baseline + stroke.offset,
        run.width,
        stroke.thickness.max(THINNEST_LINE),
    )
}

fn add(fills: &mut Vec<Fill>, fill: Fill) {
    const TOUCHING: f32 = 0.01;
    let continued = fills.iter_mut().rev().find(|previous| {
        previous.color == fill.color
            && previous.area.y == fill.area.y
            && previous.area.height == fill.area.height
            && (previous.area.right() - fill.area.x).abs() < TOUCHING
    });
    match continued {
        Some(previous) => previous.area.width = fill.area.right() - previous.area.x,
        None => fills.push(fill),
    }
}
