use crate::sample::{at, build, paragraph};
use odist_core::edit::{
    ChapterDetails, DetailsError, OwnField, WordGoal, set_details, set_word_goal,
};
use odist_core::{Document, History, Id, Operation, Selection, Transaction};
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

#[test]
fn a_word_goal_is_kept_beside_the_other_details_and_can_be_undone() {
    let document = build(vec![paragraph("text")]).unwrap();
    let selection = Selection::at(at(&document, 0, 2));
    let mut history = History::new(document.clone(), Id::generate(), Id::generate());
    let goal = WordGoal::new(2_000);
    assert_eq!(WordGoal::of(&document), None);
    assert!(set_word_goal(&document, selection, None).is_empty());
    history
        .commit(set_word_goal(&document, selection, goal))
        .unwrap();
    assert_eq!(WordGoal::of(history.document()), goal);
    let named = changed(history.document(), &details("Start", "", &[]));
    history.commit(named).unwrap();
    assert_eq!(WordGoal::of(history.document()), goal);
    let read = ChapterDetails::of(history.document());
    assert_eq!(read, details("Start", "", &[]));
    history
        .commit(set_word_goal(history.document(), selection, None))
        .unwrap();
    assert_eq!(all_of(history.document()), [("title", "Start")]);
    for _ in 0..3 {
        history.undo(0).unwrap();
    }
    assert!(*history.document() == document);
}

#[test]
fn only_a_whole_number_above_nothing_is_a_word_goal() {
    assert_eq!(WordGoal::new(0), None);
    assert_eq!(WordGoal::new(u32::MAX), WordGoal::new(WordGoal::MOST));
    for (value, words) in [
        (json!(500), Some(500)),
        (json!(0), None),
        (json!(-5), None),
        (json!("500"), None),
        (json!(1.5), None),
        (json!(u64::MAX), Some(WordGoal::MOST)),
    ] {
        assert_eq!(WordGoal::from_json(&value).map(WordGoal::words), words);
    }
}
