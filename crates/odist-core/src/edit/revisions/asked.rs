use super::changing::{RevisionError, create_revision, mark_block, mark_place};
use super::place::{RevisedPlace, revised_part_at};
use crate::edit::annotating::unmark;
use crate::edit::builder::Builder;
use crate::edit::comments::{COMMENT, comments};
use crate::{Annotation, Document, Id, Operation, Selection, Transaction};
use std::sync::Arc;

pub fn create_revision_for_comment(
    document: &Document,
    selection: Selection,
    comment: Id,
    author: Id,
    now_ms: i64,
) -> Result<Transaction, RevisionError> {
    let comments = comments(document);
    let asked = comments.iter().find(|known| known.remark.id == comment);
    let asked = asked.ok_or(RevisionError::NotHere)?;
    let words = Selection {
        anchor: asked.start,
        caret: asked.end,
    };
    let mut edit = create_revision(document, words, author, now_ms)?;
    let changed = document.performing_all(&edit.operations);
    let changed = changed.map_err(|_| RevisionError::NotHere)?;
    let part = revised_part_at(&changed, words).ok_or(RevisionError::NotHere)?;
    let mut builder = Builder::new(&changed, words);
    unmark(&mut builder, comment);
    hang_on(&mut builder, comment, Some(part.id));
    let bound = builder.finish_keeping_selection();
    edit.operations.extend(bound.operations);
    edit.selection_before = Some(selection);
    edit.selection_after = Some(words);
    Ok(edit)
}

pub(super) fn leave_comments_on_words(builder: &mut Builder, part: Id, place: &RevisedPlace) {
    let records = builder.document().annotations();
    let asked = records.filter(|record| &*record.kind == COMMENT && record.parent == Some(part));
    let asked: Vec<Id> = asked.map(|record| record.id).collect();
    for comment in asked {
        hang_on(builder, comment, None);
        match place {
            RevisedPlace::Text { start, end } if start == end => {
                mark_block(builder, comment, start.node);
            }
            _ => mark_place(builder, comment, place),
        }
    }
}

fn hang_on(builder: &mut Builder, comment: Id, part: Option<Id>) {
    let Some(from) = builder.document().annotation(comment).cloned() else {
        return;
    };
    if from.parent != part {
        let to = Annotation {
            parent: part,
            ..Annotation::clone(&from)
        };
        let to = Arc::new(to);
        builder.push(Operation::ChangeAnnotation { from, to });
    }
}
