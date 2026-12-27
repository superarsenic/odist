use super::annotating::{released_annotations, remove_lost_records};
use super::builder::Builder;
use super::calculating::{may_change_formulas, settle_formulas};
use super::captions::{changes_caption_numbers, may_change_captions, number_captions};
use super::footnotes::{changes_footnotes, settle_footnotes};
use super::revisions::{may_change_revisions, settle_revisions};
use crate::{Bias, Document, Operation, Position, Selection, Transaction};

pub fn settled(document: &Document, mut transaction: Transaction) -> Transaction {
    let touches_footnotes = transaction
        .operations
        .iter()
        .any(|operation| changes_footnotes(document, operation));
    let may_lose_records = !released_annotations(&transaction.operations).is_empty();
    let may_renumber = transaction
        .operations
        .iter()
        .any(|operation| may_change_captions(document, operation));
    let may_recalculate = transaction
        .operations
        .iter()
        .any(|operation| may_change_formulas(document, operation));
    let touches_revisions = may_change_revisions(document, &transaction.operations);
    let changes_nothing_else = !touches_footnotes && !may_lose_records && !touches_revisions;
    if changes_nothing_else && !may_renumber && !may_recalculate {
        return transaction;
    }
    let Ok(changed) = document.performing_all(&transaction.operations) else {
        return transaction;
    };
    let renumbers = may_renumber
        && transaction
            .operations
            .iter()
            .any(|operation| changes_caption_numbers(document, &changed, operation));
    let already_done = transaction.operations.len();
    let mut builder = Builder::continuing(changed, transaction.operations.clone());
    if touches_footnotes {
        settle_footnotes(&mut builder);
    }
    if may_recalculate {
        let settled = builder.operations().len();
        settle_formulas(document, &mut builder);
        let calculated = builder.operations().get(settled..).unwrap_or_default();
        let removes_marks = calculated
            .iter()
            .any(|operation| changes_footnotes(document, operation));
        if removes_marks {
            settle_footnotes(&mut builder);
        }
    }
    let added = builder.operations().get(already_done..).unwrap_or_default();
    let notes_hold_captions = added
        .iter()
        .any(|operation| may_change_captions(builder.document(), operation));
    if renumbers || notes_hold_captions {
        number_captions(&mut builder);
    }
    if touches_revisions {
        settle_revisions(document, &mut builder);
    }
    let released = released_annotations(builder.operations());
    remove_lost_records(&mut builder, released);
    let Some((settled, operations)) = builder.into_parts() else {
        return transaction;
    };
    let added = operations.get(already_done..).unwrap_or_default();
    transaction.selection_after = transaction.selection_after.map(|selection| Selection {
        anchor: followed(&settled, added, selection.anchor),
        caret: followed(&settled, added, selection.caret),
    });
    transaction.operations = operations;
    transaction
}

fn followed(document: &Document, operations: &[Operation], position: Position) -> Position {
    operations
        .iter()
        .try_fold(position, |position, operation| {
            operation.map_position(position, Bias::After)
        })
        .filter(|position| document.holds_position(*position))
        .or_else(|| {
            let last = document.last_body_block()?;
            Some(Position::new(last.id, last.text_length()))
        })
        .unwrap_or(position)
}
