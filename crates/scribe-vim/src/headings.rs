use crate::Direction;
use crate::page::Page;
use scribe_core::{NodeKind, Position, StyleRef};

pub type Levels<'l> = &'l dyn Fn(StyleRef) -> u8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Section {
    pub heading: usize,
    pub end: usize,
}

pub fn heading_away(
    page: &Page,
    from: Position,
    direction: Direction,
    count: u32,
    same_level: bool,
    levels: Levels<'_>,
) -> Option<Position> {
    let here = page.index_of(from.node);
    let level_at = |block: usize| levels(page.style(block));
    let wanted = (0..=here)
        .rev()
        .map(level_at)
        .find(|level| *level > 0)
        .filter(|_| same_level);
    let fits = |block: &usize| match wanted {
        Some(level) => level_at(*block) == level,
        None => level_at(*block) > 0,
    };
    let steps = usize::try_from(count).unwrap_or(usize::MAX);
    let block = match direction {
        Direction::Forward => (here + 1..=page.last()).filter(fits).take(steps).last(),
        Direction::Backward => {
            let end = here + usize::from(from.offset.0 > 0);
            (0..end).rev().filter(fits).take(steps).last()
        }
    };
    block.map(|block| page.at(block, 0))
}

pub fn section_around(
    page: &Page,
    block: usize,
    count: u32,
    levels: Levels<'_>,
) -> Option<Section> {
    let outwards = usize::try_from(count).ok()?.saturating_sub(1);
    sections_of(page, levels)
        .into_iter()
        .rev()
        .filter(|section| (section.heading..section.end).contains(&block))
        .nth(outwards)
}

fn sections_of(page: &Page, levels: Levels<'_>) -> Vec<Section> {
    let document = page.document();
    let end = document
        .blocks()
        .take_while(|node| !is_in_notes(page, node.parent))
        .count();
    let headings: Vec<Heading> = document
        .blocks()
        .take(end)
        .enumerate()
        .map(|(block, node)| Heading {
            block,
            level: levels(node.style),
            is_nested: node.parent.is_some(),
        })
        .filter(|heading| heading.level > 0)
        .collect();
    headings
        .iter()
        .enumerate()
        .map(|(index, heading)| Section {
            heading: heading.block,
            end: headings[index + 1..]
                .iter()
                .find(|later| heading.ends_before(later))
                .map_or(end, |later| later.block),
        })
        .collect()
}

fn is_in_notes(page: &Page, parent: Option<scribe_core::Id>) -> bool {
    let document = page.document();
    parent.is_some_and(|parent| {
        document
            .node(parent)
            .into_iter()
            .chain(document.ancestors(parent))
            .any(|node| node.kind == NodeKind::Notes)
    })
}

struct Heading {
    block: usize,
    level: u8,
    is_nested: bool,
}

impl Heading {
    fn ends_before(&self, later: &Self) -> bool {
        self.is_nested || (!later.is_nested && later.level <= self.level)
    }
}
