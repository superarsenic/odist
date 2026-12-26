use crate::sample::{at, build, paragraph};
use scribe_core::edit::{ChapterDetails, DetailsError, OwnField, set_details};
use scribe_core::{Document, History, Id, Operation, Selection, Transaction};
use serde_json::json;

fn field(name: &str, value: &str) -> OwnField {
    OwnField {
        name: name.to_owned(),
        value: value.to_owned(),
    }
}

fn details(title: &str, author: &str, own: &[OwnField]) -> ChapterDetails {
    ChapterDetails {
        title: title.to_owned(),
        author: author.to_owned(),
        own: own.to_vec(),
    }
}

fn changed(document: &Document, wanted: &ChapterDetails) -> Transaction {
    set_details(document, Selection::at(at(document, 0, 2)), wanted).unwrap()
}

fn all_of(document: &Document) -> Vec<(&str, &str)> {
    let details = document.details().iter();
    details
        .map(|(name, value)| (name, value.as_str().unwrap_or("no text")))
        .collect()
}

#[test]
fn details_are_changed_in_one_step_that_can_be_undone() {
    let document = build(vec![paragraph("text")]).unwrap();
    let mut history = History::new(document.clone(), Id::generate(), Id::generate());
    let wanted = details(" The \t start ", "Ann", &[field("Status", "Draft")]);
    let edit = changed(history.document(), &wanted);
    assert_eq!(edit.selection_after, edit.selection_before);
    history.commit(edit).unwrap();
    let shown = [
        ("author", "Ann"),
        ("custom/Status", "Draft"),
        ("title", "The start"),
    ];
    assert_eq!(all_of(history.document()), shown);
    let read = ChapterDetails::of(history.document());
    assert_eq!(
        read,
        details("The start", "Ann", &[field("Status", "Draft")])
    );
    assert!(changed(history.document(), &read).is_empty());

    history
        .commit(changed(history.document(), &details("", "Ben", &[])))
        .unwrap();
    assert_eq!(all_of(history.document()), [("author", "Ben")]);
    history.undo(0).unwrap();
    assert_eq!(all_of(history.document()), shown);
    history.undo(0).unwrap();
    assert!(*history.document() == document);
}

#[test]
fn details_of_other_programs_stay() {
    let set = |name: &str, value| Operation::SetDetail {
        name: name.into(),
        from: None,
        to: Some(value),
    };
    let foreign = vec![
        set("acme/rating", json!("5")),
        set("custom/Pages", json!([1, 2])),
        set("title", json!("One")),
    ];
    let document = build(vec![paragraph("text")]).unwrap();
    let document = document.apply(&Transaction::new(foreign)).unwrap();
    assert_eq!(ChapterDetails::of(&document), details("One", "", &[]));
    let after = document
        .apply(&changed(&document, &details("", "Ben", &[])))
        .unwrap();
    let kept = [
        ("acme/rating", "5"),
        ("author", "Ben"),
        ("custom/Pages", "no text"),
    ];
    assert_eq!(all_of(&after), kept);
}

#[test]
fn details_that_cannot_be_kept_are_refused_with_a_reason() {
    let document = build(vec![paragraph("text")]).unwrap();
    let refused = |wanted: &ChapterDetails| {
        let selection = Selection::at(at(&document, 0, 0));
        set_details(&document, selection, wanted).err()
    };
    let own = |fields: &[OwnField]| refused(&details("", "", fields));
    assert_eq!(own(&[field(" ", "Draft")]), Some(DetailsError::NeedsName));
    let twice = [field("Status", "Draft"), field(" Status ", "Done")];
    assert_eq!(
        own(&twice),
        Some(DetailsError::NamedTwice("Status".to_owned()))
    );
    let long = "é".repeat(100);
    assert_eq!(
        own(&[field(&long, "x")]),
        Some(DetailsError::TooLong(long.clone()))
    );
    let title = details(&"x".repeat(10_001), "", &[]);
    assert_eq!(
        refused(&title),
        Some(DetailsError::TooLong("Title".to_owned()))
    );
    assert_eq!(own(&[field("", ""), field("Status", "")]), None);
}
