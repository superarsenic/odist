use crate::builder::SPACES_THAT_MAY_HANG;
use crate::segments::StyledText;
use parley::{BreakLines, Layout};
use scribe_core::LINE_BREAK;
use std::ops::Range;

const LONG_GAP: &str = "   ";

#[derive(Clone, Copy)]
enum LongerLine {
    Characters(u32),
    ToTheLineBreak,
}

#[derive(Clone, Copy)]
struct Widths {
    first: f32,
    other: f32,
}

impl Widths {
    fn of_line(self, index: usize) -> f32 {
        if index == 0 { self.first } else { self.other }
    }
}

pub(crate) fn break_lines(
    layout: &mut Layout<()>,
    styled: &StyledText,
    max_width: Option<f32>,
    first_line_indent: f32,
) {
    let other = max_width.unwrap_or(f32::INFINITY);
    let widths = Widths {
        first: other - first_line_indent,
        other,
    };
    let mut longer: Vec<(usize, LongerLine)> = Vec::new();
    break_with(layout, widths, &longer);
    if max_width.is_none() || !styled.text.contains(LONG_GAP) {
        return;
    }
    let characters: Vec<char> = styled.text.chars().collect();
    let mut settled = 0;
    while let Some((index, line)) = line_with_room(layout, styled, &characters, widths, settled) {
        longer.push((index, line));
        settled = index + 1;
        break_with(layout, widths, &longer);
    }
}

fn break_with(layout: &mut Layout<()>, widths: Widths, longer: &[(usize, LongerLine)]) {
    let mut breaker = layout.break_lines();
    breaker.state_mut().set_layout_max_advance(f32::INFINITY);
    let mut longer = longer.iter().copied().peekable();
    let mut index = 0;
    while !breaker.is_done() {
        let special = longer.next_if(|(line, _)| *line == index);
        break_line(
            &mut breaker,
            widths.of_line(index),
            special.map(|(_, line)| line),
        );
        index += 1;
    }
    breaker.finish();
}

fn break_line(breaker: &mut BreakLines<'_, ()>, width: f32, longer: Option<LongerLine>) {
    let width = match longer {
        Some(LongerLine::Characters(count)) => {
            breaker.break_next_with_length(count);
            return;
        }
        Some(LongerLine::ToTheLineBreak) => f32::INFINITY,
        None => width,
    };
    breaker.state_mut().set_line_max_advance(width);
    breaker.break_next();
}

fn line_with_room(
    layout: &Layout<()>,
    styled: &StyledText,
    characters: &[char],
    widths: Widths,
    settled: usize,
) -> Option<(usize, LongerLine)> {
    let advances = advances_of(layout, styled, characters.len());
    layout
        .lines()
        .enumerate()
        .skip(settled)
        .find_map(|(index, line)| {
            let bytes = line.text_range();
            let start = styled.chars.char_at(bytes.start) as usize;
            let end = styled.chars.char_at(bytes.end) as usize;
            let grown = grown_end(characters, &advances, start..end, widths.of_line(index));
            let longer = if characters.get(grown) == Some(&LINE_BREAK) {
                LongerLine::ToTheLineBreak
            } else {
                LongerLine::Characters(u32::try_from(grown - start).ok()?)
            };
            (grown > end).then_some((index, longer))
        })
}

fn grown_end(characters: &[char], advances: &[f32], line: Range<usize>, width: f32) -> usize {
    let is_space = |index: usize| characters.get(index) == Some(&' ');
    let mut end = line.end;
    while end > line.start && is_space(end - 1) && is_space(end) {
        let first_hanging = end + 1 - SPACES_THAT_MAY_HANG;
        if advances[line.start..first_hanging].iter().sum::<f32>() > width {
            break;
        }
        end += 1;
    }
    end
}

fn advances_of(layout: &Layout<()>, styled: &StyledText, length: usize) -> Vec<f32> {
    let mut advances = vec![0.0; length];
    for run in layout.lines().flat_map(|line| line.runs()) {
        for cluster in run.clusters() {
            let start = styled.chars.char_at(cluster.text_range().start);
            advances[start as usize] = cluster.advance();
        }
    }
    advances
}
