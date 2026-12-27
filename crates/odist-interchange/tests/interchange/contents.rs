use crate::documents::{build, paragraph};
use odist_core::edit::{self, ContentsSetting};
use odist_core::{Document, Headings, Node, Position, Selection, StyleRef, StyleSheet, Text};
use odist_interchange::{Assets, CopiedText, Listed, plain_text_with, to_html, to_markdown};

fn heading(level: u8, text: &str) -> Node {
    paragraph(text).styled(StyleRef::Heading(level))
}

fn chapter() -> Document {
    build(vec![
        Node::contents(),
        heading(2, "Early & *odd*"),
        heading(1, "The Harbour, 1890"),
        heading(3, "Боль"),
        heading(1, "The Harbour, 1890"),
        heading(4, "Hidden"),
    ])
}

fn all_levels(document: &Document) -> Document {
    let block = document.block_at(0).unwrap().id;
    let on = Selection::at(Position::new(block, 0));
    let setting = edit::set_contents(document, on, ContentsSetting::Levels(6));
    document.apply(&setting).unwrap()
}

#[test]
fn markdown_has_a_linked_list_of_the_headings() {
    let sheet = StyleSheet::default();
    let written = to_markdown(&chapter(), &sheet, &Assets::new(), "");
    let expected = "- [Early \\& \\*odd\\*](<#early--odd>)\n\
                    - [The Harbour, 1890](<#the-harbour-1890>)\n  \
                    - [Боль](<#боль>)\n\
                    - [The Harbour, 1890](<#the-harbour-1890-1>)\n\n";
    assert!(written.starts_with(expected), "{written}");
    let written = to_markdown(&all_levels(&chapter()), &sheet, &Assets::new(), "");
    assert!(written.contains("\n  - [Hidden](<#hidden>)\n"), "{written}");
}

#[test]
fn plain_text_has_a_simple_list() {
    let sheet = StyleSheet::default();
    let document = chapter();
    let written = plain_text_with(&document, &Listed::own(&document, &sheet));
    let expected = "Early & *odd*\nThe Harbour, 1890\n  Боль\nThe Harbour, 1890\nEarly";
    assert!(written.starts_with(expected), "{written}");
}

#[test]
fn html_has_nested_lists_that_are_closed() {
    let written = to_html(
        &all_levels(&chapter()),
        &StyleSheet::default(),
        &Assets::new(),
    );
    let count = |tag: &str| written.matches(tag).count();
    assert!(written.contains("Early &amp; *odd*"));
    assert_eq!(count("<ul>"), count("</ul>"));
    assert_eq!(count("<li>"), 5);
    assert_eq!(count("</li>"), 5);
    assert_eq!(count("<ul>"), 3);
}

#[test]
fn a_copied_table_of_contents_brings_its_entries() {
    let sheet = StyleSheet::default();
    let headings = Headings::of(&chapter(), sheet.resolved(), &[]).into();
    let fragment = build(vec![
        Node::contents(),
        Node::paragraph(Text::plain("after")),
    ]);
    let copied = CopiedText::of(&fragment, &sheet, &Assets::new(), &headings);
    assert!(copied.text.contains("  Боль\n"), "{}", copied.text);
    assert!(copied.html.contains("<li>Боль"));
}
