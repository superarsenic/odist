use super::record::{Record, Revision};
use crate::{CharOffset, Document, Id, Node, NodeKind, Position, Selection};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RevisedPlace {
    Blocks(Vec<Id>),
    Text { start: Position, end: Position },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RevisedPart {
    pub id: Id,
    pub place: RevisedPlace,
    pub shown: Id,
    pub revisions: Vec<Revision>,
}

impl RevisedPlace {
    pub fn range(&self, document: &Document) -> Option<(Position, Position)> {
        match self {
            Self::Text { start, end } => Some((*start, *end)),
            Self::Blocks(blocks) => {
                let first = first_block(document, *blocks.first()?)?;
                let last = last_block(document, *blocks.last()?)?;
                let end = Position::new(last.id, last.text_length());
                Some((Position::new(first.id, 0), end))
            }
        }
    }

    pub(super) fn covers(&self, document: &Document, selection: Selection) -> bool {
        match self {
            Self::Blocks(blocks) => [selection.anchor, selection.caret].iter().all(|position| {
                let mut blocks = blocks.iter();
                blocks.any(|block| is_in_block(document, position.node, *block))
            }),
            Self::Text { start, end } => {
                let (from, to) = document.ordered(selection);
                is_in_order(document, *start, from) && is_in_order(document, to, *end)
            }
        }
    }

    pub(super) fn overlaps(&self, document: &Document, other: &Self) -> bool {
        let (Some(one), Some(two)) = (self.range(document), other.range(document)) else {
            return false;
        };
        let is_before = |end: Position, start: Position| match (self, other) {
            (Self::Text { .. }, Self::Text { .. }) => is_in_order(document, end, start),
            _ => {
                let order = document.compare_nodes(end.node, start.node);
                order.is_some_and(std::cmp::Ordering::is_lt)
            }
        };
        !is_before(one.1, two.0) && !is_before(two.1, one.0)
    }
}

fn is_in_block(document: &Document, id: Id, block: Id) -> bool {
    id == block || document.is_within(id, block)
}

fn is_in_order(document: &Document, one: Position, two: Position) -> bool {
    let order = document.compare_positions(one, two);
    order.is_some_and(std::cmp::Ordering::is_le)
}

fn first_block(document: &Document, id: Id) -> Option<&Node> {
    let node = document.node(id)?;
    if node.is_container() {
        document.first_block_within(id).map(|node| &**node)
    } else {
        Some(node)
    }
}

fn last_block(document: &Document, id: Id) -> Option<&Node> {
    let node = document.node(id)?;
    if node.is_container() {
        document.last_block_within(id).map(|node| &**node)
    } else {
        Some(node)
    }
}

pub fn has_revisions(document: &Document) -> bool {
    document
        .annotations()
        .any(|annotation| Record::of(annotation).is_some())
}

pub fn revised_parts(document: &Document) -> Vec<RevisedPart> {
    let mut records: HashMap<Id, Record> = document
        .annotations()
        .filter_map(|annotation| Some((annotation.id, Record::of(annotation)?)))
        .collect();
    if records.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<(Id, RevisedPlace)> = Vec::new();
    let mut open: Vec<Id> = document.roots().iter().rev().copied().collect();
    while let Some(id) = open.pop() {
        let Some(node) = document.node(id) else {
            continue;
        };
        for mark in node.annotations.iter() {
            if let Some(record) = records.get(&mark.annotation) {
                let offset = record.empty_at.map(|at| at.min(node.text_length()));
                add_block(&mut found, mark.annotation, id, offset);
            }
        }
        let mut start = 0;
        for run in node.text().into_iter().flat_map(|text| text.runs()) {
            let end = start + run.length;
            for mark in run.marks.annotations.iter() {
                if records.contains_key(&mark.annotation) {
                    let range = (Position::new(id, start), Position::new(id, end));
                    add_text(&mut found, mark.annotation, range);
                }
            }
            start = end;
        }
        open.extend(node.children().iter().rev().copied());
    }
    found
        .into_iter()
        .filter_map(|(id, place)| {
            let record = records.remove(&id)?;
            Some(RevisedPart {
                id,
                place,
                shown: record.shown,
                revisions: record.revisions,
            })
        })
        .collect()
}

fn add_block(found: &mut Vec<(Id, RevisedPlace)>, part: Id, node: Id, empty_at: Option<u32>) {
    let known = found.iter_mut().find(|(id, _)| *id == part);
    match (known, empty_at) {
        (Some((_, RevisedPlace::Blocks(blocks))), _) => blocks.push(node),
        (Some((_, place @ RevisedPlace::Text { .. })), None) => {
            *place = RevisedPlace::Blocks(vec![node]);
        }
        (Some(_), Some(_)) => {}
        (None, None) => found.push((part, RevisedPlace::Blocks(vec![node]))),
        (None, Some(offset)) => {
            let start = Position::new(node, offset);
            found.push((part, RevisedPlace::Text { start, end: start }));
        }
    }
}

fn add_text(found: &mut Vec<(Id, RevisedPlace)>, part: Id, range: (Position, Position)) {
    let known = found.iter_mut().find(|(id, _)| *id == part);
    match known {
        Some((_, RevisedPlace::Text { start, end })) => {
            if start == end {
                *start = range.0;
            }
            *end = range.1;
        }
        Some(_) => {}
        None => {
            let (start, end) = range;
            found.push((part, RevisedPlace::Text { start, end }));
        }
    }
}

pub fn revised_part_at(document: &Document, selection: Selection) -> Option<RevisedPart> {
    revised_parts(document)
        .into_iter()
        .find(|part| part.place.covers(document, selection))
}

pub(super) fn place_of_selection(
    document: &Document,
    selection: Selection,
) -> Option<RevisedPlace> {
    let mut spans = document.selected_spans(selection);
    if spans.len() > 1 && spans.last().is_some_and(|span| span.to == CharOffset(0)) {
        spans.pop();
    }
    let (first, last) = (spans.first()?, spans.last()?);
    let node = document.node(first.node)?;
    let is_part_of_a_paragraph = spans.len() == 1
        && !first.is_empty()
        && (first.from > CharOffset(0) || first.to < CharOffset(node.text_length()));
    if is_part_of_a_paragraph {
        return Some(RevisedPlace::Text {
            start: Position::new(node.id, first.from.0),
            end: Position::new(node.id, first.to.0),
        });
    }
    let holder = document
        .ancestors(first.node)
        .find(|node| node.holds_blocks() && document.is_within(last.node, node.id))
        .map(|node| node.id);
    let siblings = document.siblings(holder);
    let index_of = |id: Id| {
        let mut siblings = siblings.iter();
        siblings.position(|sibling| is_in_block(document, id, *sibling))
    };
    let blocks = siblings.get(index_of(first.node)?..=index_of(last.node)?)?;
    let holds_notes = blocks.iter().any(|id| {
        let node = document.node(*id);
        node.is_none_or(|node| node.kind == NodeKind::Notes)
    });
    (!holds_notes).then(|| RevisedPlace::Blocks(blocks.to_vec()))
}
