use super::builder::Builder;
use crate::{CharOffset, Document, Id, Marks, Position, Selection, Transaction, attribute};
use std::sync::Arc;

fn speaking(marks: &Marks, language: Option<&Arc<str>>) -> Marks {
    Marks {
        language: language.cloned(),
        ..marks.clone()
    }
}

fn whole_paragraph(document: &Document, caret: Position) -> Selection {
    let length = document
        .node(caret.node)
        .map_or(0, |node| node.text_length());
    Selection {
        anchor: Position::new(caret.node, 0),
        caret: Position::new(caret.node, length),
    }
}

pub fn language_of_text(document: &Document, selection: Selection) -> Option<Arc<str>> {
    super::common_marks(document, selection).language
}

pub fn set_text_language(
    document: &Document,
    selection: Selection,
    language: Option<&str>,
) -> Transaction {
    let language: Option<Arc<str>> = language.map(Arc::from);
    let mut builder = Builder::new(document, selection);
    let changed = if selection.is_empty() {
        whole_paragraph(document, selection.caret)
    } else {
        selection
    };
    for span in document.selected_spans(changed) {
        builder.format(span.node, span.from, span.to, |marks| {
            speaking(marks, language.as_ref())
        });
    }
    builder.finish_keeping_selection()
}

pub fn set_chapter_language(
    document: &Document,
    selection: Selection,
    language: Option<&str>,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    builder.set_detail(attribute::LANGUAGE, language.map(Into::into));
    builder.finish_keeping_selection()
}

pub fn with_language_in_text(document: &Document) -> Document {
    let Some(language) = document.language().map(Arc::from) else {
        return document.clone();
    };
    let first = document.first_block().map_or(Id::NIL, |node| node.id);
    let mut builder = Builder::new(document, Selection::at(Position::new(first, 0)));
    for block in document.blocks() {
        let end = CharOffset(block.text_length());
        builder.format(block.id, CharOffset(0), end, |marks| {
            speaking(marks, Some(marks.language.as_ref().unwrap_or(&language)))
        });
    }
    document
        .apply(&builder.finish_keeping_selection())
        .unwrap_or_else(|_| document.clone())
}
