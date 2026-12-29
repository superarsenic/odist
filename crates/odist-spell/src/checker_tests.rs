use crate::{Checker, UnknownCount, Wanted, count_unknown};
use odist_core::{
    AnnotationMark, AnnotationRole, CharacterStyleRef, Document, DocumentParts, Id, MarkRun, Marks,
    Node, Text,
};
use std::sync::Arc;

fn wanted(language: &str, own: &[&str]) -> Wanted {
    Wanted {
        language: language.into(),
        own_words: Arc::new(own.iter().copied().collect()),
    }
}

fn document(texts: Vec<Text>) -> Document {
    let nodes = texts.into_iter().map(Node::paragraph).collect();
    Document::from_parts(DocumentParts::in_order(Id::generate(), nodes)).unwrap()
}

fn marked(parts: &[(&str, Marks)]) -> Text {
    let mut content = String::new();
    let mut runs = Vec::new();
    for (text, marks) in parts {
        content.push_str(text);
        runs.push(MarkRun {
            length: text.chars().count() as u32,
            marks: marks.clone(),
        });
    }
    Text::from_runs(&content, runs).unwrap()
}

fn unknown(checker: &mut Checker, text: Text, wanted: &Wanted) -> Vec<(u32, u32)> {
    let document = document(vec![text]);
    let words = checker.check(&document, wanted);
    let ranges = words.in_node(document.block_at(0).unwrap()).into_iter();
    ranges.map(|range| (range.start.0, range.end.0)).collect()
}

fn deleted() -> Marks {
    let mark = AnnotationMark {
        annotation: Id::generate(),
        role: AnnotationRole::Deletion,
    };
    Marks {
        annotations: std::iter::once(mark).collect(),
        ..Marks::default()
    }
}

#[test]
fn language_and_own_words_decide_what_is_unknown() {
    let mut checker = Checker::default();
    let text = || Text::plain("Strahd likes colour");
    let mut found = |language, own: &[&str]| unknown(&mut checker, text(), &wanted(language, own));
    assert_eq!(found("en-US", &[]), [(0, 6), (13, 19)]);
    assert_eq!(found("en-GB", &[]), [(0, 6)]);
    assert_eq!(found("en-GB", &["Strahd"]), []);
    assert_eq!(found("fi", &[]), []);
}

#[test]
fn code_and_deleted_text_are_not_checked() {
    let mut checker = Checker::default();
    let code = Marks {
        style: Some(CharacterStyleRef::Code),
        ..Marks::default()
    };
    let text = marked(&[
        ("run ", Marks::default()),
        ("lsblkk", code),
        (" and wro", Marks::default()),
        ("oo", deleted()),
        ("ng wr", Marks::default()),
        ("o", deleted()),
        ("ng", Marks::default()),
    ]);
    assert_eq!(unknown(&mut checker, text, &wanted("en", &[])), [(23, 28)]);
}

#[test]
fn a_passage_in_another_language_uses_its_own_dictionary() {
    let mut checker = Checker::default();
    let of = |tag: &str| Marks {
        language: Some(tag.into()),
        ..Marks::default()
    };
    let text = marked(&[
        ("color ", Marks::default()),
        ("colour color ", of("en-GB")),
        ("hyvää päivää", of("fi")),
    ]);
    assert_eq!(
        unknown(&mut checker, text, &wanted("en-US", &[])),
        [(13, 18)]
    );
}

#[test]
fn soft_hyphens_inside_a_word_do_not_matter() {
    let mut checker = Checker::default();
    let text = Text::plain("won\u{AD}der\u{AD}ful wro\u{AD}nngg");
    assert_eq!(unknown(&mut checker, text, &wanted("en", &[])), [(12, 20)]);
}

#[test]
fn marks_follow_their_words_until_the_next_check() {
    let mut checker = Checker::default();
    let document = document(vec![Text::plain("teh end, wierd story, recieve")]);
    let words = checker.check(&document, &wanted("en", &[]));
    assert_eq!(words.count(), 3);
    let node = document.block_at(0).unwrap();
    let after = |text: &str| {
        let changed = Node {
            content: odist_core::Content::Text(Text::plain(text)),
            ..(**node).clone()
        };
        let ranges = words.in_node(&changed).into_iter();
        ranges
            .map(|range| (range.start.0, range.end.0))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        after("teh end, wierd story, recieve"),
        [(0, 3), (9, 14), (22, 29)]
    );
    assert_eq!(after("teh end, weird story, recieve"), [(0, 3), (22, 29)]);
    assert_eq!(
        after("teh happy end, wierd story, recieve"),
        [(0, 3), (15, 20), (28, 35)]
    );
    assert_eq!(after("teh story, recieve"), [(0, 3), (11, 18)]);
    assert_eq!(after("teh end, wierd story, recieved"), [(0, 3), (9, 14)]);
    assert_eq!(after(""), []);
}

#[test]
fn unknown_words_are_counted_through_several_documents() {
    let documents = [
        document(vec![
            Text::plain("Strahd’s wierd castle"),
            Text::plain("Strahd and Barovia"),
        ]),
        document(vec![Text::plain("The Barovia of Strahd's father")]),
    ];
    let counted = |own: &[&str]| -> Vec<(String, usize)> {
        let counts = count_unknown(documents.iter(), &wanted("en-US", own)).into_iter();
        counts
            .map(|UnknownCount { word, count }| (word, count))
            .collect()
    };
    let named = |word: &str, count| (word.to_owned(), count);
    assert_eq!(
        counted(&[]),
        [named("Strahd", 3), named("Barovia", 2), named("wierd", 1)]
    );
    assert_eq!(counted(&["Strahd", "Barovia"]), [named("wierd", 1)]);
}
