use crate::page::Page;
use crate::sample::{comment, document_of, everything};
use scribe_core::edit;
use scribe_core::{
    AnnotationRole, Document, History, Id, Marks, Operation, Origin, Selection, Transaction,
};
use serde_json::json;
use std::sync::Arc;

fn with_detail(document: &Document, name: &str, value: &str) -> Document {
    let operation = Operation::SetDetail {
        name: name.into(),
        from: None,
        to: Some(json!(value)),
    };
    document.apply(&Transaction::new(vec![operation])).unwrap()
}

fn annotated(document: Document, offset: u32) -> Document {
    let page = Page::from(document);
    let marked = page.between((0, 0), (0, offset));
    page.after(|document| edit::annotate(document, marked, &comment(), AnnotationRole::Range))
        .document
}

fn with_footnote(document: Document) -> Document {
    let page = Page::from(document);
    let caret = page.caret(0, 5);
    let insert = |document: &Document| edit::insert_footnote(document, caret, &Marks::default());
    page.after(insert).document
}

fn assert_same_content(one: &Document, other: &Document) {
    let nodes = |document: &Document| {
        let mut open: Vec<Id> = document.roots().to_vec();
        let mut found = Vec::new();
        while let Some(node) = open.pop().and_then(|id| document.node(id)) {
            open.extend(node.children());
            found.push(Arc::clone(node));
        }
        found
    };
    let annotations = |document: &Document| {
        let mut found: Vec<_> = document.annotations().cloned().collect();
        found.sort_by_key(|annotation| annotation.id);
        found
    };
    assert_eq!(one.roots(), other.roots());
    assert_eq!(nodes(one), nodes(other));
    assert_eq!(annotations(one), annotations(other));
    assert_eq!(one.details(), other.details());
}

#[test]
fn importing_replaces_a_new_document_in_one_undoable_transaction() {
    let fresh = document_of(&[""]);
    let wanted = document_of(&["One", "Two"]);
    let mut history = History::new(fresh.clone(), Id::generate(), Id::generate());
    history
        .commit(edit::replace_document(&fresh, &wanted))
        .unwrap();
    assert_same_content(history.document(), &wanted);
    assert_eq!(history.document().id(), fresh.id());
    assert_eq!(history.log().len(), 1);
    let transaction = &history.log()[0].transaction;
    assert_eq!(transaction.origin, Origin::Import);
    let start = Page::from(wanted).caret(0, 0);
    assert_eq!(transaction.selection_after, Some::<Selection>(start));
    history.undo(0).unwrap();
    assert_eq!(history.document(), &fresh);
}

#[test]
fn everything_in_a_document_is_replaced() {
    let plain = with_detail(&document_of(&["old"]), "author", "Ann");
    let plain = with_detail(&annotated(plain, 2), "title", "Old");
    let rich = with_detail(&annotated(with_footnote(everything()), 3), "author", "Zoë");
    let rich = with_detail(&rich, "custom/Status", "Draft");
    assert!(rich.notes().is_some());
    for (from, to) in [(&plain, &rich), (&rich, &plain), (&rich, &rich)] {
        let mut page = Page::from(from.clone());
        page.change(|document| edit::replace_document(document, to));
        assert_same_content(&page.document, to);
    }
}
