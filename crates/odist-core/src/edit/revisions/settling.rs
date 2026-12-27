use super::changing::{change_record, mark_block, mark_text};
use super::place::{has_revisions, revised_parts};
use super::record::Record;
use crate::edit::builder::Builder;
use crate::{AnnotationMark, Bias, CharOffset, Document, Id, Operation, Position, Text};
use std::collections::HashSet;

pub(in crate::edit) fn may_change_revisions(document: &Document, operations: &[Operation]) -> bool {
    let changes_content = operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::InsertText { .. }
                | Operation::DeleteText { .. }
                | Operation::InsertNode { .. }
        )
    });
    changes_content && has_revisions(document)
}

pub(in crate::edit) fn revision_typed_into(
    document: &Document,
    start: Position,
    end: Position,
) -> Option<AnnotationMark> {
    let mark_at = |node: Id, offset: u32| {
        let marks = document.node(node)?.text()?.marks_at(CharOffset(offset))?;
        let mut marks = marks.annotations.iter().copied();
        marks.find(|mark| {
            let annotation = document.annotation(mark.annotation);
            annotation.is_some_and(|annotation| Record::of(annotation).is_some())
        })
    };
    let before = start.offset.0.checked_sub(1);
    if let Some(mark) = before.and_then(|before| mark_at(start.node, before)) {
        return Some(mark);
    }
    let first = mark_at(start.node, start.offset.0)?;
    let replaces_only_it = end.offset.0 > 0
        && start != end
        && mark_at(end.node, end.offset.0 - 1).is_some_and(|last| last == first);
    let starts_the_paragraph = start == end && start.offset.0 == 0;
    (replaces_only_it || starts_the_paragraph).then_some(first)
}

pub(in crate::edit) fn settle_revisions(before: &Document, builder: &mut Builder) {
    let operations = builder.operations().to_vec();
    fill_empty_parts(before, builder, &operations);
    include_what_was_inserted_inside(before, builder, &operations);
    keep_emptied_parts(before, builder, &operations);
}

fn record_in(document: &Document, part: Id) -> Option<Record> {
    Record::of(document.annotation(part)?)
}

fn followed(operation: &Operation, position: Position) -> Position {
    let moved = operation.map_position(position, Bias::Before);
    moved.unwrap_or(position)
}

fn fill_empty_parts(before: &Document, builder: &mut Builder, operations: &[Operation]) {
    let empty = before.annotations().filter_map(|annotation| {
        let record = Record::of(annotation)?;
        Some((annotation.id, record.empty_at?))
    });
    for (part, offset) in empty {
        let holder = before
            .nodes
            .values()
            .find(|node| node.annotations.holds(part));
        let Some(mut record) = record_in(builder.document(), part) else {
            continue;
        };
        let (Some(holder), true) = (holder, record.empty_at == Some(offset)) else {
            continue;
        };
        let mut place = Position::new(holder.id, offset);
        let mut written: Option<Position> = None;
        for operation in operations {
            match operation {
                Operation::InsertText { node, offset, text }
                    if written.is_none() && Position::new(*node, offset.0) == place =>
                {
                    written = Some(Position::new(*node, offset.0 + text.len().0));
                }
                _ => {
                    place = followed(operation, place);
                    written = written.map(|end| followed(operation, end));
                }
            }
        }
        record.empty_at = Some(place.offset.0);
        if let Some(end) = written.filter(|end| *end != place)
            && let Some(node) = builder.node(place.node)
        {
            builder.set_annotations(node.id, node.annotations.without(part));
            mark_text(builder, part, place, end);
            record.empty_at = None;
        }
        change_record(builder, part, &record);
    }
}

fn include_what_was_inserted_inside(
    before: &Document,
    builder: &mut Builder,
    operations: &[Operation],
) {
    let inserted: HashSet<Id> = operations
        .iter()
        .filter_map(|operation| match operation {
            Operation::InsertNode { node, .. } if before.node(node.id).is_none() => Some(node.id),
            _ => None,
        })
        .collect();
    for id in &inserted {
        let document = builder.document();
        let Some(node) = document.node(*id) else {
            continue;
        };
        let siblings = document.siblings(node.parent);
        let Some(index) = siblings.iter().position(|sibling| sibling == id) else {
            continue;
        };
        let parts_of = |id: &Id| -> Vec<Id> {
            let marks = document.node(*id).into_iter();
            let marks = marks.flat_map(|node| node.annotations.iter());
            marks
                .map(|mark| mark.annotation)
                .filter(|part| {
                    record_in(document, *part).is_some_and(|record| record.empty_at.is_none())
                })
                .collect()
        };
        let is_older = |sibling: &&Id| !inserted.contains(sibling);
        let earlier = siblings.iter().take(index).rev().find(is_older);
        let later = siblings.iter().skip(index + 1).find(is_older);
        let (Some(earlier), Some(later)) = (earlier, later) else {
            continue;
        };
        let later = parts_of(later);
        let shared = parts_of(earlier)
            .into_iter()
            .find(|part| later.contains(part));
        if let Some(part) = shared {
            mark_block(builder, part, *id);
        }
    }
}

fn keep_emptied_parts(before: &Document, builder: &mut Builder, operations: &[Operation]) {
    let deletes_marked_text = operations.iter().any(
        |operation| matches!(operation, Operation::DeleteText { text, .. } if is_marked(text)),
    );
    if !deletes_marked_text {
        return;
    }
    let placed: HashSet<Id> = revised_parts(builder.document())
        .iter()
        .map(|part| part.id)
        .collect();
    let lost: Vec<Id> = before
        .annotations()
        .map(|annotation| annotation.id)
        .filter(|id| !placed.contains(id))
        .collect();
    for part in lost {
        let record = record_in(builder.document(), part);
        let Some(mut record) = record.filter(Record::has_a_choice) else {
            continue;
        };
        let emptied = operations
            .iter()
            .enumerate()
            .rev()
            .find_map(|(index, operation)| {
                let Operation::DeleteText { node, offset, text } = operation else {
                    return None;
                };
                let mut runs = text.runs().iter();
                let is_whole = runs.all(|run| run.marks.annotations.holds(part));
                is_whole.then_some((index, Position::new(*node, offset.0)))
            });
        let Some((index, place)) = emptied else {
            continue;
        };
        let mut later = operations.iter().skip(index + 1);
        let place = later.try_fold(place, |place, operation| {
            operation.map_position(place, Bias::Before)
        });
        let place = place.filter(|place| builder.document().holds_position(*place));
        if let Some(place) = place {
            mark_block(builder, part, place.node);
            record.empty_at = Some(place.offset.0);
            change_record(builder, part, &record);
        }
    }
}

fn is_marked(text: &Text) -> bool {
    let mut runs = text.runs().iter();
    runs.any(|run| !run.marks.annotations.is_empty())
}
