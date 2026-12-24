use super::breaks::frame_around;
use super::builder::Builder;
use super::typing::typing_marks;
use crate::{
    Alignment, AnnotationSet, Document, Id, Look, MAX_TEXT_COLUMNS, Marks, Node, Selection,
    StyleRef, Transaction, attribute,
};
use serde_json::Value;

pub fn common_marks(document: &Document, selection: Selection) -> Marks {
    if selection.is_empty() {
        return typing_marks(document, selection);
    }
    let common = document
        .selected_spans(selection)
        .into_iter()
        .filter_map(|span| {
            let text = document.node(span.node)?.text()?;
            Some(text.runs_between(span.from, span.to))
        })
        .flatten()
        .map(|run| run.marks)
        .reduce(|common, marks| common.shared_with(&marks))
        .unwrap_or_default();
    Marks {
        object: None,
        annotations: AnnotationSet::default(),
        ..common
    }
}

pub fn change_formatting(
    document: &Document,
    selection: Selection,
    change: &dyn Fn(&Node, &Marks) -> Marks,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    for span in document.selected_spans(selection) {
        if let Some(node) = document.node(span.node) {
            builder.change_marks(span.node, span.from, span.to, |marks| {
                change(node, &marks.look_only()).with_content_of(marks)
            });
        }
    }
    builder.finish_keeping_selection()
}

pub fn toggle_look(document: &Document, selection: Selection, look: Look) -> Transaction {
    let is_removed = common_marks(document, selection).look.contains(look);
    change_formatting(document, selection, &|_, marks| Marks {
        look: if is_removed {
            marks.look.without(look)
        } else {
            marks.look.with(look)
        },
        ..marks.clone()
    })
}

pub fn set_style(document: &Document, selection: Selection, style: StyleRef) -> Transaction {
    change_blocks(document, selection, |builder, id| {
        builder.set_style(id, style);
    })
}

pub fn set_attribute(
    document: &Document,
    selection: Selection,
    name: &str,
    value: Option<&Value>,
) -> Transaction {
    change_blocks(document, selection, |builder, id| {
        builder.set_attribute(id, name, value.cloned());
    })
}

pub fn set_alignment(
    document: &Document,
    selection: Selection,
    alignment: Alignment,
) -> Transaction {
    let value = alignment.to_attribute();
    set_attribute(document, selection, attribute::ALIGNMENT, value.as_ref())
}

pub fn text_columns_of(document: &Document, block: Id) -> Option<u8> {
    frame_around(document, block)
        .or_else(|| document.node(block))?
        .columns()
}

pub fn set_text_columns(
    document: &Document,
    selection: Selection,
    columns: Option<u8>,
) -> Transaction {
    let value: Option<Value> = columns.map(|columns| columns.clamp(1, MAX_TEXT_COLUMNS).into());
    change_blocks(document, selection, |builder, id| {
        let holder = match frame_around(document, id) {
            Some(frame) => frame.id,
            None if document.footnote_holding(id).is_some() => return,
            None => id,
        };
        builder.set_attribute(holder, attribute::COLUMNS, value.clone());
    })
}

fn change_blocks(
    document: &Document,
    selection: Selection,
    change: impl Fn(&mut Builder, Id),
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    for span in document.selected_spans(selection) {
        change(&mut builder, span.node);
    }
    builder.finish_keeping_selection()
}
