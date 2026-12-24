use crate::builder::SPACES_THAT_MAY_HANG;
use parley::{FloatedBox, Layout, YieldData};
use std::ops::Range;

const SHORTEST_LONG_GAP: usize = SPACES_THAT_MAY_HANG + 1;
const SMALLEST_DIFFERENCE: f32 = 0.01;

#[derive(Clone, Copy)]
struct GapSpot {
    gap: usize,
    space: usize,
}

struct LongGap {
    bytes: Range<usize>,
    advances: Vec<f32>,
}

pub(crate) fn markers_of_long_gaps(text: &str) -> impl Iterator<Item = FloatedBox> {
    long_gaps(text)
        .into_iter()
        .enumerate()
        .map(|(gap, bytes)| FloatedBox {
            id: gap as u64,
            index: bytes.start,
        })
}

pub(crate) fn break_lines(
    layout: &mut Layout<()>,
    text: &str,
    max_width: Option<f32>,
    first_line_indent: f32,
) -> usize {
    let Some(width) = max_width else {
        return break_with(layout, &[], f32::INFINITY, f32::INFINITY);
    };
    let gaps = long_gaps(text);
    if gaps.is_empty() {
        return break_with(layout, &[], width - first_line_indent, width);
    }
    let measuring = break_with(layout, &[], f32::INFINITY, f32::INFINITY);
    let gaps = measured(layout, gaps);
    measuring + break_with(layout, &gaps, width - first_line_indent, width)
}

fn break_with(layout: &mut Layout<()>, gaps: &[LongGap], first: f32, other: f32) -> usize {
    let mut breaker = layout.break_lines();
    breaker.state_mut().set_layout_max_advance(f32::INFINITY);
    breaker.state_mut().set_line_max_advance(first);
    let mut width = first;
    let mut next_line_starts_in = None;
    let mut steps = 0;
    while let Some(reached) = breaker.break_next() {
        steps += 1;
        let (spot, before) = match reached {
            YieldData::FloatedBox(marker) => {
                let start = GapSpot {
                    gap: marker.index,
                    space: 0,
                };
                (Some(start), marker.advance)
            }
            YieldData::LineBreak(_) => {
                width = other;
                breaker.state_mut().set_line_max_advance(width);
                (next_line_starts_in.take(), 0.0)
            }
            YieldData::MaxHeightExceeded(_) => (None, 0.0),
        };
        let gap = spot.and_then(|spot| Some((spot, gaps.get(spot.gap)?)));
        if let Some((spot, gap)) = gap {
            let line = LineInGap::new(&gap.advances[spot.space..], before, width);
            breaker.state_mut().set_line_max_advance(line.width);
            next_line_starts_in = line.goes_on_after.map(|spaces| GapSpot {
                space: spot.space + spaces,
                ..spot
            });
        }
    }
    breaker.finish();
    steps
}

struct LineInGap {
    width: f32,
    goes_on_after: Option<usize>,
}

impl LineInGap {
    fn new(spaces: &[f32], before: f32, width: f32) -> Self {
        let mut visible = before;
        let mut count = SPACES_THAT_MAY_HANG.min(spaces.len());
        while count < spaces.len() {
            visible += spaces[count - SPACES_THAT_MAY_HANG];
            if visible > width {
                break;
            }
            count += 1;
        }
        let used = before + spaces[..count].iter().sum::<f32>();
        Self {
            width: width.max(used + SMALLEST_DIFFERENCE),
            goes_on_after: (count < spaces.len()).then_some(count),
        }
    }
}

fn long_gaps(text: &str) -> Vec<Range<usize>> {
    let mut gaps = Vec::new();
    let mut start = 0;
    for part in text.split_inclusive(|character| character != ' ') {
        let spaces = part.bytes().take_while(|&byte| byte == b' ').count();
        if spaces >= SHORTEST_LONG_GAP {
            gaps.push(start..start + spaces);
        }
        start += part.len();
    }
    gaps
}

fn measured(layout: &Layout<()>, gaps: Vec<Range<usize>>) -> Vec<LongGap> {
    let mut gaps: Vec<LongGap> = gaps
        .into_iter()
        .map(|bytes| LongGap {
            advances: vec![0.0; bytes.len()],
            bytes,
        })
        .collect();
    for run in layout.lines().flat_map(|line| line.runs()) {
        for cluster in run.clusters() {
            let byte = cluster.text_range().start;
            let next = gaps.partition_point(|gap| gap.bytes.end <= byte);
            if let Some(gap) = gaps.get_mut(next).filter(|gap| gap.bytes.contains(&byte)) {
                gap.advances[byte - gap.bytes.start] = cluster.advance();
            }
        }
    }
    gaps
}
