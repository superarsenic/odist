use super::builder::Builder;
use super::table_rows::Side;
use crate::{Document, Id, Node, OBJECT_CHARACTER, Operation, Selection, StyleRef, Transaction};
use std::cmp::Ordering;
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Section {
    pub heading: Id,
    pub level: u8,
    pub ends_before: Option<Id>,
    pub is_movable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum OutlineChange {
    Nothing,
    Titles,
    Sections,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outline {
    sections: Vec<Section>,
}

impl Outline {
    pub fn of(document: &Document, level_of: &dyn Fn(StyleRef) -> u8) -> Self {
        let mut sections: Vec<Section> = document
            .body_blocks()
            .map(|node| Section {
                heading: node.id,
                level: level_of(node.style),
                ends_before: None,
                is_movable: node.parent.is_none(),
            })
            .filter(|section| section.level > 0)
            .collect();
        find_ends(&mut sections);
        Self { sections }
    }

    pub fn follow(
        &mut self,
        document: &Document,
        transaction: &Transaction,
        level_of: &dyn Fn(StyleRef) -> u8,
    ) -> OutlineChange {
        let touched = transaction
            .operations
            .iter()
            .map(|operation| touched_by(document, operation, level_of))
            .max()
            .unwrap_or(OutlineChange::Nothing);
        if touched < OutlineChange::Sections {
            return touched;
        }
        let before = std::mem::replace(self, Self::of(document, level_of));
        if *self == before {
            OutlineChange::Titles
        } else {
            OutlineChange::Sections
        }
    }

    pub fn sections(&self) -> &[Section] {
        &self.sections
    }

    pub fn index_around(&self, document: &Document, node: Id) -> Option<usize> {
        let starts_before = |section: &Section| {
            document
                .compare_nodes(section.heading, node)
                .is_some_and(Ordering::is_le)
        };
        self.sections.partition_point(starts_before).checked_sub(1)
    }

    pub fn can_move(&self, heading: Id, side: Side) -> bool {
        self.move_of(heading, side).is_some()
    }

    fn move_of(&self, heading: Id, side: Side) -> Option<Move> {
        let sections: Vec<Section> = self
            .sections
            .iter()
            .filter(|section| section.is_movable)
            .copied()
            .collect();
        let index = sections
            .iter()
            .position(|section| section.heading == heading)?;
        let to = match side {
            Side::Before => Some(place_before(&sections, index)?),
            Side::After => place_after(&sections, index)?,
        };
        Some(Move {
            first: heading,
            end: sections.get(index)?.ends_before,
            to,
        })
    }
}

struct Move {
    first: Id,
    end: Option<Id>,
    to: Option<Id>,
}

struct Swap {
    first: Range<usize>,
    second: Range<usize>,
}

fn find_ends(sections: &mut [Section]) {
    let mut following: Option<Id> = None;
    let mut enclosing: Vec<(Id, u8)> = Vec::new();
    for section in sections.iter_mut().rev() {
        if section.is_movable {
            while enclosing
                .last()
                .is_some_and(|(_, level)| *level > section.level)
            {
                enclosing.pop();
            }
            section.ends_before = enclosing.last().map(|(heading, _)| *heading);
            enclosing.push((section.heading, section.level));
        } else {
            section.ends_before = following;
        }
        following = Some(section.heading);
    }
}

pub fn heading_title(heading: &Node) -> String {
    let text = heading.text().map(|text| text.as_str()).unwrap_or_default();
    let shown = text.replace(OBJECT_CHARACTER, "");
    shown.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn touched_by(
    document: &Document,
    operation: &Operation,
    level_of: &dyn Fn(StyleRef) -> u8,
) -> OutlineChange {
    let is_heading = |node: &Node| level_of(node.style) > 0;
    let (is_touched, change) = match operation {
        Operation::InsertText { node, .. } | Operation::DeleteText { node, .. } => (
            document.node(*node).is_some_and(|node| is_heading(node)),
            OutlineChange::Titles,
        ),
        Operation::InsertNode { node, .. } | Operation::RemoveNode { node, .. } => {
            (is_heading(node), OutlineChange::Sections)
        }
        Operation::SetStyle { from, to, .. } => {
            (level_of(*from) != level_of(*to), OutlineChange::Sections)
        }
        Operation::MoveNode { node, .. } => (
            document.blocks_within(*node).any(|block| is_heading(block)),
            OutlineChange::Sections,
        ),
        _ => (false, OutlineChange::Nothing),
    };
    if is_touched {
        change
    } else {
        OutlineChange::Nothing
    }
}

fn place_before(sections: &[Section], moved: usize) -> Option<Id> {
    let (earlier, following) = sections.split_at_checked(moved)?;
    let level = following.first()?.level;
    let deeper = earlier
        .iter()
        .rev()
        .take_while(|section| section.level > level)
        .count();
    let (enclosing, deeper) = earlier.split_at_checked(moved - deeper)?;
    let first_deeper = deeper.first().map(|section| section.heading);
    let Some((previous, further)) = enclosing.split_last() else {
        return first_deeper;
    };
    if previous.level == level {
        return Some(previous.heading);
    }
    let joins_an_earlier_part = || further.iter().any(|section| section.level < level);
    first_deeper.or_else(|| joins_an_earlier_part().then_some(previous.heading))
}

fn place_after(sections: &[Section], moved: usize) -> Option<Option<Id>> {
    let section = sections.get(moved)?;
    let next = section.ends_before?;
    let index = sections
        .iter()
        .position(|section| section.heading == next)?;
    let next = sections.get(index)?;
    Some(if next.level == section.level {
        next.ends_before
    } else {
        sections.get(index + 1).map(|section| section.heading)
    })
}

pub fn move_section(
    document: &Document,
    selection: Selection,
    outline: &Outline,
    heading: Id,
    side: Side,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let swap = outline
        .move_of(heading, side)
        .and_then(|wanted| swap_for(document, &wanted));
    if let Some(swap) = swap {
        builder.push_all(moves(document.body_roots(), swap));
        builder.ensure_trailing_paragraph();
    }
    builder.finish_keeping_selection()
}

fn swap_for(document: &Document, wanted: &Move) -> Option<Swap> {
    let roots = document.body_roots();
    let index_of = |heading: Id| roots.iter().position(|root| *root == heading);
    let place_of = |heading: Option<Id>| heading.map_or(Some(roots.len()), index_of);
    let first = index_of(wanted.first)?;
    let end = place_of(wanted.end)?;
    let to = place_of(wanted.to)?;
    if to < first {
        Some(Swap {
            first: to..first,
            second: first..end,
        })
    } else {
        (first < end && end < to).then_some(Swap {
            first: first..end,
            second: end..to,
        })
    }
}

fn moves(roots: &[Id], swap: Swap) -> Vec<Operation> {
    let before = |index: usize| roots.get(index.checked_sub(1)?).copied();
    let front = before(swap.first.start);
    let (moved, from_after, mut to_after) = if swap.second.len() < swap.first.len() {
        let last_kept = before(swap.first.end);
        (swap.second, last_kept, front)
    } else {
        let last_kept = before(swap.second.end);
        (swap.first, front, last_kept)
    };
    let moved = roots.get(moved).unwrap_or_default();
    moved
        .iter()
        .map(|node| Operation::MoveNode {
            node: *node,
            from_parent: None,
            from_after,
            to_parent: None,
            to_after: to_after.replace(*node),
        })
        .collect()
}
