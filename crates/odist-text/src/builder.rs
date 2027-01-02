use crate::breaking::{LineRoom, Tab, break_lines, markers_in};
use crate::faces::{Faces, ShapingChoice};
use crate::fonts::{FontSources, Fonts};
use crate::layout::ParagraphLayout;
use crate::lines::LineComposer;
use crate::segments::{Segment, StyledText};
use crate::style::{LayoutStyle, StyledSpan};
use parley::{InlineBox, Layout, LineBreakContext, VerticalAlign};
use std::ops::Range;
use std::sync::{Arc, OnceLock};

pub(crate) const SPACES_THAT_MAY_HANG: usize = 2;

#[derive(Clone)]
pub struct Typesetter {
    faces: Faces,
}

struct ShapingRun {
    segment: usize,
    range: Range<u32>,
    choice: ShapingChoice,
}

impl Typesetter {
    pub fn new(fonts: Fonts) -> Self {
        Self {
            faces: Faces::new(fonts),
        }
    }

    pub fn with_bundled_fonts() -> Self {
        Self::new(Fonts::new(FontSources::Bundled))
    }

    pub fn fonts(&mut self) -> &mut Fonts {
        &mut self.faces.fonts
    }

    pub fn lay_out(
        &mut self,
        text: &str,
        style: &LayoutStyle,
        spans: &[StyledSpan],
        max_width: Option<f32>,
    ) -> ParagraphLayout {
        let max_width = max_width.filter(|width| *width > 0.0 && width.is_finite());
        let styled = StyledText::new(text, style, spans, &mut self.faces);
        let mut tabs = Vec::new();
        let shaped = (!styled.text.is_empty()).then(|| {
            let mut shaped = self.shape(&styled);
            let room = LineRoom {
                width: max_width.unwrap_or(f32::INFINITY),
                first_line_indent: style.first_line_indent,
                tabs: &style.tabs,
            };
            let broken = break_lines(&mut shaped, &styled.text, &room);
            let in_text = |tab: &Tab| (styled.chars.char_at(tab.byte), tab.width);
            tabs = broken.tabs.iter().map(in_text).collect();
            shaped
        });
        let right_to_left = shaped.as_ref().is_some_and(Layout::is_rtl);
        let mut composer =
            LineComposer::new(&styled, style, max_width, right_to_left, &mut self.faces);
        composer.tabs = tabs;
        for line in shaped.iter().flat_map(|layout| layout.lines()) {
            composer.add(&line);
        }
        let lines = composer.finish();
        ParagraphLayout {
            text: Arc::from(styled.text),
            chars: styled.chars,
            graphemes: styled.graphemes,
            lines,
            max_width,
            right_to_left,
            alignment: style.alignment,
            first_line_indent: style.first_line_indent,
            words: OnceLock::new(),
        }
    }

    fn shape(&mut self, styled: &StyledText) -> Layout<()> {
        let mut builder =
            self.faces
                .shaping
                .style_run_builder(&mut self.faces.fonts.context, 1.0, false);
        builder.set_line_break_override(Some(&break_after_hanging_spaces_and_before_tabs));
        let mut known: Vec<(usize, ShapingChoice)> = Vec::new();
        for run in shaping_runs(styled) {
            let face = &styled.segments[run.segment].style.face;
            let same = known.iter().position(|(segment, choice)| {
                *choice == run.choice && styled.segments[*segment].style.face == *face
            });
            let index = match same {
                Some(index) => u16::try_from(index).unwrap_or(0),
                None if known.len() < usize::from(u16::MAX) => {
                    known.push((run.segment, run.choice));
                    builder.push_style(face.text_style(run.choice), None)
                }
                None => 0,
            };
            let bytes = styled.chars.byte_at(run.range.start)..styled.chars.byte_at(run.range.end);
            builder.push_style_run(index, bytes);
        }
        for inline_box in inline_boxes(styled) {
            builder.push_inline_box(inline_box);
        }
        for marker in markers_in(&styled.text) {
            builder.push_floated_box(marker);
        }
        builder.build(&styled.text)
    }
}

fn shaping_runs(styled: &StyledText) -> Vec<ShapingRun> {
    let mut runs: Vec<ShapingRun> = Vec::with_capacity(styled.segments.len());
    let mut characters = styled.text.chars();
    let mut spaces = 0;
    for (index, segment) in styled.segments.iter().enumerate() {
        let first_run = runs.len();
        for position in segment.start..segment.end {
            let character = characters.next();
            spaces = if character == Some(' ') {
                spaces + 1
            } else {
                0
            };
            let keeps_spaces = spaces > SPACES_THAT_MAY_HANG || character == Some('\t');
            let continued = runs[first_run..]
                .last_mut()
                .filter(|run| run.choice.keeps_spaces == keeps_spaces);
            match continued {
                Some(run) => run.range.end = position + 1,
                None => runs.push(ShapingRun {
                    segment: index,
                    range: position..position + 1,
                    choice: choice_for(segment, keeps_spaces),
                }),
            }
        }
    }
    runs
}

fn choice_for(segment: &Segment, keeps_spaces: bool) -> ShapingChoice {
    ShapingChoice {
        size: segment.drawn_size(),
        letter_spacing: segment.style.letter_spacing,
        small_caps: segment.style.look.contains(odist_core::Look::SMALL_CAPS),
        keeps_spaces,
    }
}

fn inline_boxes(styled: &StyledText) -> impl Iterator<Item = InlineBox> + '_ {
    styled.segments.iter().flat_map(move |segment| {
        let object = segment.style.object;
        (segment.start..segment.end).filter_map(move |offset| {
            object.map(|object| InlineBox {
                id: u64::from(offset),
                index: styled.chars.byte_at(offset),
                width: object.width,
                height: object.height(),
                baseline: Some(object.ascent),
                vertical_align: VerticalAlign::BASELINE,
            })
        })
    })
}

fn break_after_hanging_spaces_and_before_tabs(context: LineBreakContext) -> Option<bool> {
    let only_spaces = context.before_before == Some(' ') && context.before == ' ';
    let is_allowed = (only_spaces && context.after == ' ') || context.after == '\t';
    is_allowed.then_some(true)
}

#[cfg(test)]
mod tests {
    use super::{LineRoom, StyledText, Typesetter, break_lines};
    use crate::{LayoutStyle, Tabs};

    #[test]
    fn long_gaps_take_one_step_more_each_and_no_further_passes() {
        const LINES: usize = 300;
        let gap = " ".repeat(40);
        let text = format!("some words that fill most of a line{gap}").repeat(LINES);
        let mut typesetter = Typesetter::with_bundled_fonts();
        let styled = StyledText::new(&text, &LayoutStyle::default(), &[], &mut typesetter.faces);
        let mut shaped = typesetter.shape(&styled);
        let room = LineRoom {
            width: 400.0,
            first_line_indent: 0.0,
            tabs: &Tabs::default(),
        };
        let steps = break_lines(&mut shaped, &styled.text, &room).steps;
        assert!(shaped.len() >= LINES);
        assert_eq!(steps, shaped.len() + 1 + 2 * LINES);
    }
}
