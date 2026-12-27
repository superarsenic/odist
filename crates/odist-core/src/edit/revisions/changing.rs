use super::asked::leave_comments_on_words;
use super::marks::{kept_changes, kept_marks, restore_marks};
use super::place::{RevisedPart, RevisedPlace, place_of_selection, revised_parts};
use super::record::{
    REVISIONS, Record, Revision, content_from, content_value, empty_content, numbered, with_record,
};
use crate::edit::annotating::unmark;
use crate::edit::builder::{Builder, empty_paragraph};
use crate::edit::copying::Copying;
use crate::edit::fragment::{copy_blocks, copy_with_deleted, paste_into, paste_notes};
use crate::{
    Annotation, AnnotationMark, AnnotationRole, AnnotationSet, Document, Id, Marks, Operation,
    Position, Selection, Transaction, UndoGrouping,
};
use std::sync::Arc;
use thiserror::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum RevisionError {
    #[error("The selection overlaps a part that already has revisions.")]
    Overlaps,
    #[error("Revisions cannot be made here.")]
    NotHere,
    #[error("The revision does not exist any more.")]
    Unknown,
    #[error("The revision cannot be read.")]
    Unreadable,
    #[error("This chapter has no revisions.")]
    NoParts,
    #[error("Another version has this name.")]
    NamedTwice,
}

pub fn create_revision(
    document: &Document,
    selection: Selection,
    author: Id,
    now_ms: i64,
) -> Result<Transaction, RevisionError> {
    let parts = revised_parts(document);
    let around = parts
        .iter()
        .find(|part| part.place.covers(document, selection));
    let added = |name: String| Revision {
        id: Id::generate(),
        name,
        created_ms: now_ms,
        hidden: None,
        marks: None,
    };
    let mut builder = Builder::new(document, selection);
    if let Some(part) = around {
        let mut record = record_of(document, part.id)?;
        hide_the_shown(document, part, &mut record);
        let revision = added(record.next_name());
        record.shown = revision.id;
        record.revisions.push(revision);
        change_record(&mut builder, part.id, &record);
        return Ok(builder.finish_keeping_selection());
    }
    let place = place_of_selection(document, selection).ok_or(RevisionError::NotHere)?;
    if parts
        .iter()
        .any(|part| part.place.overlaps(document, &place))
    {
        return Err(RevisionError::Overlaps);
    }
    let original = Revision {
        hidden: Some(content_value(&content_at(document, &place))),
        marks: kept_changes(document, &place),
        ..added(numbered(1))
    };
    let shown = added(numbered(2));
    let record = Record {
        shown: shown.id,
        empty_at: None,
        revisions: vec![original, shown],
    };
    let annotation = Annotation {
        id: Id::generate(),
        kind: REVISIONS.into(),
        author,
        created_ms: now_ms,
        parent: None,
        text: "".into(),
        former_look: None,
        data: record.value(),
    };
    let part = annotation.id;
    builder.push(Operation::InsertAnnotation(Arc::new(annotation)));
    mark_place(&mut builder, part, &place);
    Ok(builder.finish_keeping_selection())
}

pub fn show_revision(
    document: &Document,
    selection: Selection,
    part: Id,
    revision: Id,
) -> Result<Transaction, RevisionError> {
    let mut builder = Builder::new(document, selection);
    let parts = revised_parts(document);
    let found = parts.iter().find(|known| known.id == part);
    let found = found.ok_or(RevisionError::Unknown)?;
    let mut record = record_of(document, part)?;
    if record.shown == revision {
        return Ok(builder.finish_keeping_selection());
    }
    let holds_others = parts
        .iter()
        .any(|other| other.id != part && other.place.overlaps(document, &found.place));
    if holds_others {
        return Err(RevisionError::Overlaps);
    }
    hide_the_shown(document, found, &mut record);
    let marks = kept_marks(document, &found.place);
    let shown = record.shown;
    if let Some(shown) = record.revisions.iter_mut().find(|one| one.id == shown) {
        shown.marks = marks;
    }
    let wanted = record.revisions.iter_mut().find(|one| one.id == revision);
    let wanted = wanted.ok_or(RevisionError::Unknown)?;
    let content = wanted.hidden.take();
    let marks = wanted.marks.take();
    let content = content.as_ref().and_then(content_from);
    let content = content.ok_or(RevisionError::Unreadable)?;
    record.shown = revision;
    record.empty_at = None;
    let caret = match &found.place {
        RevisedPlace::Blocks(blocks) => replace_blocks(&mut builder, part, blocks, &content),
        RevisedPlace::Text { start, end } => {
            let (start, end) = (*start, *end);
            let end = replace_text(&mut builder, part, start, end, &content);
            record.empty_at = (start == end).then_some(start.offset.0);
            Some(start)
        }
    };
    change_record(&mut builder, part, &record);
    if let Some(marks) = marks {
        let parts = revised_parts(builder.document());
        if let Some(shown) = parts.iter().find(|known| known.id == part) {
            restore_marks(&mut builder, &shown.place, &marks);
        }
    }
    builder.ensure_trailing_paragraph();
    let caret = caret.ok_or(RevisionError::Unreadable)?;
    Ok(builder.finish(UndoGrouping::Separate, caret))
}

pub fn rename_revision(
    document: &Document,
    selection: Selection,
    part: Id,
    revision: Id,
    name: &str,
) -> Result<Transaction, RevisionError> {
    let mut builder = Builder::new(document, selection);
    let mut record = record_of(document, part)?;
    let renamed = record.revisions.iter_mut().find(|one| one.id == revision);
    let renamed = renamed.ok_or(RevisionError::Unknown)?;
    let name = name.trim();
    if !name.is_empty() {
        name.clone_into(&mut renamed.name);
    }
    change_record(&mut builder, part, &record);
    Ok(builder.finish_keeping_selection())
}

pub fn delete_revision(
    document: &Document,
    selection: Selection,
    part: Id,
    revision: Id,
) -> Result<Transaction, RevisionError> {
    let mut builder = Builder::new(document, selection);
    let mut record = record_of(document, part)?;
    let index = record.revisions.iter().position(|one| one.id == revision);
    let index = index.ok_or(RevisionError::Unknown)?;
    if record.shown == revision {
        let neighbour = record.revisions.get(index.checked_sub(1).unwrap_or(1));
        let neighbour = neighbour.ok_or(RevisionError::Unknown)?.id;
        return delete_the_shown(document, selection, part, revision, neighbour);
    }
    record.revisions.remove(index);
    change_record(&mut builder, part, &record);
    if record.has_a_choice() {
        return Ok(builder.finish_keeping_selection());
    }
    let place = revised_parts(document)
        .into_iter()
        .find(|known| known.id == part)
        .map(|known| known.place);
    if let Some(place) = place {
        leave_comments_on_words(&mut builder, part, &place);
    }
    unmark(&mut builder, part);
    Ok(builder.finish_keeping_selection())
}

fn delete_the_shown(
    document: &Document,
    selection: Selection,
    part: Id,
    revision: Id,
    neighbour: Id,
) -> Result<Transaction, RevisionError> {
    let mut edit = show_revision(document, selection, part, neighbour)?;
    let changed = document.performing_all(&edit.operations);
    let changed = changed.map_err(|_| RevisionError::Unreadable)?;
    let after = edit.selection_after.unwrap_or(selection);
    let deleted = delete_revision(&changed, after, part, revision)?;
    edit.operations.extend(deleted.operations);
    Ok(edit)
}

pub fn revision_content(document: &Document, part: &RevisedPart, revision: Id) -> Option<Document> {
    if part.shown == revision {
        return Some(content_at(document, &part.place));
    }
    let found = part.revisions.iter().find(|one| one.id == revision)?;
    content_from(found.hidden.as_ref()?)
}

fn record_of(document: &Document, part: Id) -> Result<Record, RevisionError> {
    let annotation = document.annotation(part);
    let record = annotation.and_then(|annotation| Record::of(annotation));
    record.ok_or(RevisionError::Unknown)
}

pub(super) fn change_record(builder: &mut Builder, part: Id, record: &Record) {
    let Some(from) = builder.document().annotation(part).cloned() else {
        return;
    };
    let to = with_record(&from, record);
    if from != to {
        builder.push(Operation::ChangeAnnotation { from, to });
    }
}

fn hide_the_shown(document: &Document, part: &RevisedPart, record: &mut Record) {
    let content = content_value(&content_at(document, &part.place));
    let shown = record.shown;
    let shown = record.revisions.iter_mut().find(|one| one.id == shown);
    if let Some(shown) = shown {
        shown.hidden = Some(content);
    }
}

fn content_at(document: &Document, place: &RevisedPlace) -> Document {
    match place {
        RevisedPlace::Blocks(blocks) => copy_blocks(document, blocks),
        RevisedPlace::Text { start, end } if start == end => empty_content(),
        RevisedPlace::Text { start, end } => copy_with_deleted(
            document,
            Selection {
                anchor: *start,
                caret: *end,
            },
        ),
    }
}

fn mark(part: Id) -> AnnotationMark {
    AnnotationMark {
        annotation: part,
        role: AnnotationRole::Range,
    }
}

pub(super) fn mark_place(builder: &mut Builder, part: Id, place: &RevisedPlace) {
    match place {
        RevisedPlace::Blocks(blocks) => {
            for block in blocks {
                mark_block(builder, part, *block);
            }
        }
        RevisedPlace::Text { start, end } => mark_text(builder, part, *start, *end),
    }
}

pub(super) fn mark_block(builder: &mut Builder, part: Id, block: Id) {
    builder.add_annotations(block, &AnnotationSet::from_iter([mark(part)]));
}

pub(super) fn mark_text(builder: &mut Builder, part: Id, start: Position, end: Position) {
    let selection = Selection {
        anchor: start,
        caret: end,
    };
    for span in builder.document().selected_spans(selection) {
        if !span.is_empty() {
            builder.change_marks(span.node, span.from, span.to, |marks| Marks {
                annotations: marks.annotations.with(mark(part)),
                ..marks.clone()
            });
        }
    }
}

fn replace_blocks(
    builder: &mut Builder,
    part: Id,
    blocks: &[Id],
    content: &Document,
) -> Option<Position> {
    let place = builder.document().place_of(*blocks.first()?)?;
    let holder = empty_paragraph(place.parent);
    let holder_id = holder.id;
    builder.insert_nodes(place.after, vec![holder]);
    for block in blocks {
        builder.remove_container(*block);
    }
    let page = builder.document().clone();
    let mut copying = Copying::keeping_ids(content, &page);
    let after = Some(holder_id);
    copying.copy_all(content.body_roots(), place.parent, after);
    builder.push_all(std::mem::take(&mut copying.operations));
    paste_notes(builder, copying, content);
    let siblings = builder.document().siblings(place.parent);
    let index = siblings.iter().position(|id| *id == holder_id)?;
    let count = content.body_roots().len();
    let inserted = siblings.get(index + 1..=index + count)?.to_vec();
    for block in &inserted {
        mark_block(builder, part, *block);
    }
    builder.remove_node(holder_id);
    let blocks = RevisedPlace::Blocks(inserted);
    Some(blocks.range(builder.document())?.0)
}

fn replace_text(
    builder: &mut Builder,
    part: Id,
    start: Position,
    end: Position,
    content: &Document,
) -> Position {
    if let Some(node) = builder.node(start.node) {
        builder.set_annotations(node.id, node.annotations.without(part));
    }
    let caret = builder.delete_range(start, end);
    let mut copying = Copying::from(content);
    let end = paste_into(builder, &mut copying, caret, content, content.body_roots());
    paste_notes(builder, copying, content);
    if caret == end {
        mark_block(builder, part, caret.node);
    } else {
        mark_text(builder, part, caret, end);
    }
    end
}
