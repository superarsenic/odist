use crate::page::Page;
use crate::sample::{build, paragraph};
use odist_core::edit::{self, is_followed_by_body, may_end_typed_marks};
use odist_core::{
    CharacterStyleRef, ColorChoice, Document, Look, Marks, NamedColor, StyleRef, Transaction,
};
use std::sync::Arc;

fn address(typed: &str) -> Option<Arc<str>> {
    typed.starts_with("https://").then(|| typed.into())
}

fn formatted(document: &Document, offset: u32) -> Transaction {
    let caret = odist_core::Selection::at(odist_core::Position::new(
        document.first_block().unwrap().id,
        offset,
    ));
    edit::format_typed_marks(document, caret, &address)
}

fn typed(text: &str) -> Page {
    let mut page = Page::of(&[""]);
    let mut caret = page.caret(0, 0);
    for letter in text.chars() {
        let letter = letter.to_string();
        caret = page.change(|document| {
            edit::insert_marked_text(document, caret, &letter, &Marks::default())
        });
        if may_end_typed_marks(&letter) {
            let edit = edit::format_typed_marks(&page.document, caret, &address);
            if !edit.is_empty() {
                caret = page.change(|_| edit);
            }
        }
    }
    assert_eq!(caret, page.caret(0, page.block(0).text_length()));
    page
}

#[test]
fn typed_signs_become_formatting() {
    let look = |look| Marks::of(look);
    let code = Marks {
        style: Some(CharacterStyleRef::Code),
        ..Marks::default()
    };
    let yellow = Marks {
        highlight: Some(ColorChoice::Named(NamedColor::Yellow)),
        ..Marks::default()
    };
    for (text, marks) in [
        ("a *b c*", look(Look::ITALIC)),
        ("a **b c**", look(Look::BOLD)),
        ("a ***b c***", look(Look::BOLD | Look::ITALIC)),
        ("a ~~b c~~", look(Look::STRIKETHROUGH)),
        ("a ==b c==", yellow),
        ("a `b c`", code),
    ] {
        let page = typed(text);
        assert_eq!(page.texts(), ["a b c"], "{text}");
        assert_eq!(page.runs(0), [(2, Marks::default()), (3, marks)], "{text}");
    }
    let page = typed("**a *b*** (*c*)");
    assert_eq!(page.texts(), ["a b (c)"]);
    let both = Look::BOLD | Look::ITALIC;
    let looks = [(2, Look::BOLD), (1, both), (2, Look::default())];
    assert_eq!(page.looks(0)[..3], looks);
    assert_eq!(page.looks(0)[3], (1, Look::ITALIC));
}

#[test]
fn signs_that_mark_nothing_stay_text() {
    for text in [
        "5*3*2",
        "a * b * c",
        "a* b*",
        "*a *",
        "snake*case*",
        "a ** b",
        "****",
        "*a**",
        "~a~",
        "a = b = c",
        "a == b ==",
        "\\*a*",
        "*a\\*",
        "*a\u{2028}b*",
        "(a)",
        "[a](b)",
        "[](https://a.b)",
        "![a](https://a.b)",
        "a](https://a.b)",
        "[a] (https://a.b)",
    ] {
        let page = Page::of(&[text]);
        page.assert_unchanged_by(|document| formatted(document, page.block(0).text_length()));
    }
    let page = Page::of(&["*a*b"]);
    page.assert_unchanged_by(|document| formatted(document, 3));
    let page = typed("`a*b` and c*");
    assert_eq!(page.texts(), ["a*b and c*"]);
}

#[test]
fn typed_links_become_links() {
    let page = typed("see [the *map*](https://a.b/c_(d)) now");
    assert_eq!(page.texts(), ["see the map now"]);
    let links: Vec<_> = page.runs(0).into_iter().map(|(_, run)| run.link).collect();
    let link: Option<Arc<str>> = Some("https://a.b/c_(d)".into());
    assert_eq!(links, [None, link.clone(), link, None]);
}

#[test]
fn number_signs_and_a_space_start_a_heading() {
    let start = |text: &str, style: StyleRef| {
        let page: Page = build(vec![paragraph(text).styled(style)]).unwrap().into();
        let length = text.find(' ').unwrap() as u32 + 1;
        let caret = page.caret(0, length);
        page.after(|document| edit::start_typed_format(document, caret, &is_followed_by_body))
    };
    for level in 1..=6 {
        let text = format!("{} Storm", "#".repeat(level));
        let page = start(&text, StyleRef::Body);
        assert_eq!(page.texts(), ["Storm"]);
        assert_eq!(page.block(0).style, StyleRef::Heading(level as u8));
    }
    for (text, style) in [
        ("####### a", StyleRef::Body),
        ("#a b", StyleRef::Body),
        ("# a", StyleRef::Heading(3)),
    ] {
        let page: Page = build(vec![paragraph(text).styled(style)]).unwrap().into();
        let caret = page.caret(0, text.find(' ').unwrap() as u32 + 1);
        page.assert_unchanged_by(|document| {
            edit::start_typed_format(document, caret, &is_followed_by_body)
        });
    }
}
