use crate::builder::SPACES_THAT_MAY_HANG;
use crate::tabs::{Following, Tabs, decimal_in, text_after};
use parley::{FloatedBox, Layout, YieldData};
use std::ops::Range;

pub(crate) const SMALLEST_DIFFERENCE: f32 = 0.01;
const SHORTEST_LONG_GAP: usize = SPACES_THAT_MAY_HANG + 1;

#[derive(Clone, Copy)]
struct GapSpot {
    gap: usize,
    space: usize,
}

struct LongGap {
    bytes: Range<usize>,
    advances: Vec<f32>,
}

#[derive(Clone, Copy)]
enum Mark {
    Gap(usize),
    Tab(usize),
}

#[derive(Clone, Copy)]
enum LineStart {
    Gap(GapSpot),
    Tab(usize),
}

pub(crate) struct LineRoom<'a> {
    pub(crate) width: f32,
    pub(crate) first_line_indent: f32,
    pub(crate) tabs: &'a Tabs,
}

pub(crate) struct Tab {
    pub(crate) byte: usize,
    pub(crate) width: f32,
    least: f32,
    following: Following,
}

#[derive(Default)]
pub(crate) struct Broken {
    pub(crate) steps: usize,
    pub(crate) tabs: Vec<Tab>,
}

fn marks_in(text: &str) -> Vec<(usize, Mark)> {
    let gaps = long_gaps(text).into_iter().enumerate();
    let gaps = gaps.map(|(index, bytes)| (bytes.start, Mark::Gap(index)));
    let tabs = text.match_indices('\t').enumerate();
    let tabs = tabs.map(|(index, (byte, _))| (byte, Mark::Tab(index)));
    let mut marks: Vec<_> = gaps.chain(tabs).collect();
    marks.sort_by_key(|(byte, _)| *byte);
    marks
}

pub(crate) fn markers_in(text: &str) -> impl Iterator<Item = FloatedBox> {
    let marks = marks_in(text).into_iter().enumerate();
    marks.map(|(id, (index, _))| FloatedBox {
        id: id as u64,
        index,
    })
}

pub(crate) fn break_lines(layout: &mut Layout<()>, text: &str, room: &LineRoom<'_>) -> Broken {
    let marks = marks_in(text);
    let has_tabs = marks.iter().any(|(_, mark)| matches!(mark, Mark::Tab(_)));
    let is_wrapped = room.width.is_finite();
    let mut breaking = Breaking {
        room,
        marks: Vec::new(),
        gaps: Vec::new(),
        broken: Broken::default(),
    };
    if marks.is_empty() || !(is_wrapped || has_tabs) {
        breaking.run(layout);
        return breaking.broken;
    }
    let unbroken = LineRoom {
        width: f32::INFINITY,
        ..*room
    };
    let mut measuring = Breaking {
        room: &unbroken,
        marks: Vec::new(),
        gaps: Vec::new(),
        broken: Broken::default(),
    };
    measuring.run(layout);
    breaking.broken.steps = measuring.broken.steps;
    breaking.gaps = measured(layout, long_gaps(text));
    breaking.broken.tabs = measured_tabs(layout, text);
    breaking.marks = marks.into_iter().map(|(_, mark)| mark).collect();
    breaking.run(layout);
    breaking.broken
}

struct Breaking<'a> {
    room: &'a LineRoom<'a>,
    marks: Vec<Mark>,
    gaps: Vec<LongGap>,
    broken: Broken,
}

struct LineNow {
    width: f32,
    indent: f32,
    widened: f32,
}

impl LineNow {
    fn new(room: &LineRoom<'_>, indent: f32) -> Self {
        Self {
            width: room.width - indent,
            indent,
            widened: 0.0,
        }
    }
}

impl Breaking<'_> {
    fn run(&mut self, layout: &mut Layout<()>) {
        let mut breaker = layout.break_lines();
        breaker.state_mut().set_layout_max_advance(f32::INFINITY);
        let mut line = LineNow::new(self.room, self.room.first_line_indent);
        breaker.state_mut().set_line_max_advance(line.width);
        let mut next_line_starts_in = None;
        while let Some(reached) = breaker.break_next() {
            self.broken.steps += 1;
            let (spot, before) = match reached {
                YieldData::FloatedBox(marker) => {
                    let spot = self.marks.get(marker.index).map(|mark| match *mark {
                        Mark::Gap(gap) => LineStart::Gap(GapSpot { gap, space: 0 }),
                        Mark::Tab(tab) => LineStart::Tab(tab),
                    });
                    (spot, marker.advance)
                }
                YieldData::LineBreak(_) => {
                    line = LineNow::new(self.room, 0.0);
                    breaker.state_mut().set_line_max_advance(line.width);
                    (next_line_starts_in.take(), 0.0)
                }
                YieldData::MaxHeightExceeded(_) => (None, 0.0),
            };
            match spot {
                Some(LineStart::Gap(spot)) => {
                    if let Some(gap) = self.gaps.get(spot.gap) {
                        let in_gap =
                            LineInGap::new(&gap.advances[spot.space..], before, line.width);
                        breaker.state_mut().set_line_max_advance(in_gap.width);
                        next_line_starts_in = in_gap.goes_on_after.map(|spaces| {
                            LineStart::Gap(GapSpot {
                                space: spot.space + spaces,
                                ..spot
                            })
                        });
                    }
                }
                Some(LineStart::Tab(tab)) => {
                    if self.widen(tab, before, &mut line) {
                        breaker.state_mut().set_line_max_advance(line.width);
                    } else {
                        breaker.state_mut().set_line_max_advance(before);
                        next_line_starts_in = Some(LineStart::Tab(tab));
                    }
                }
                None => {}
            }
        }
        breaker.finish();
    }

    fn widen(&mut self, tab: usize, before: f32, line: &mut LineNow) -> bool {
        let tabs = self.room.tabs;
        let x = tabs.before_text + line.indent + line.widened + before;
        let line_end = tabs.before_text + self.room.width;
        if before > 0.0 && line_end - x < SMALLEST_DIFFERENCE {
            return false;
        }
        let hangs_from = (line.indent < 0.0).then_some(tabs.before_text);
        let tab = &mut self.broken.tabs[tab];
        tab.width = tabs.width(x, (line_end, hangs_from), tab.following, tab.least);
        let widened = tab.width - tab.least;
        line.widened += widened;
        line.width = (line.width - widened).max(before + tab.least) + SMALLEST_DIFFERENCE;
        true
    }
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

fn advances(layout: &Layout<()>) -> impl Iterator<Item = (usize, f32)> + '_ {
    let runs = layout.lines().flat_map(|line| line.runs());
    runs.flat_map(|run| {
        let clusters = run.clusters();
        let measured = clusters.map(|cluster| (cluster.text_range().start, cluster.advance()));
        measured.collect::<Vec<_>>()
    })
}

fn measured(layout: &Layout<()>, gaps: Vec<Range<usize>>) -> Vec<LongGap> {
    let mut gaps: Vec<LongGap> = gaps
        .into_iter()
        .map(|bytes| LongGap {
            advances: vec![0.0; bytes.len()],
            bytes,
        })
        .collect();
    if gaps.is_empty() {
        return gaps;
    }
    for (byte, advance) in advances(layout) {
        let next = gaps.partition_point(|gap| gap.bytes.end <= byte);
        if let Some(gap) = gaps.get_mut(next).filter(|gap| gap.bytes.contains(&byte)) {
            gap.advances[byte - gap.bytes.start] = advance;
        }
    }
    gaps
}

fn measured_tabs(layout: &Layout<()>, text: &str) -> Vec<Tab> {
    let mut decimals = Vec::new();
    let mut tabs: Vec<Tab> = text
        .match_indices('\t')
        .map(|(byte, _)| {
            let after = text_after(text, byte);
            let decimal = after.start + decimal_in(&text[after.clone()]);
            decimals.push((after, decimal));
            Tab {
                byte,
                width: 0.0,
                least: 0.0,
                following: Following::default(),
            }
        })
        .collect();
    if tabs.is_empty() {
        return tabs;
    }
    for (byte, advance) in advances(layout) {
        let next = tabs.partition_point(|tab| tab.byte <= byte);
        let Some(index) = next.checked_sub(1) else {
            continue;
        };
        let tab = &mut tabs[index];
        let (after, decimal) = &decimals[index];
        if byte == tab.byte {
            tab.least = advance;
            tab.width = advance;
        } else if after.contains(&byte) {
            tab.following.width += advance;
            if byte < *decimal {
                tab.following.until_decimal += advance;
            }
        }
    }
    tabs
}
