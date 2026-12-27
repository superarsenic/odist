use crate::page::Page;
use crate::sample::{build, paragraph};
use odist_core::edit::{self, is_followed_by_body};
use odist_core::{
    Content, ContentsEntry, Document, Node, NodeKind, StyleRef, StyleSheet, attribute,
};

fn heading(level: u8, text: &str) -> Node {
    paragraph(text).styled(StyleRef::Heading(level))
}

fn listed(document: &Document) -> Vec<(u8, String)> {
    let sheet = StyleSheet::default();
    let entries = ContentsEntry::all_of(document, sheet.resolved());
    let entries = entries.iter().map(|one| (one.level, one.title.clone()));
    entries.collect()
}

fn kinds(page: &Page) -> Vec<bool> {
    let blocks = page.document.blocks();
    blocks.map(|node| node.kind == NodeKind::Contents).collect()
}

#[test]
fn a_contents_block_has_no_content_and_keeps_its_settings() {
    assert_eq!(NodeKind::from_name("contents"), NodeKind::Contents);
    assert!(build(vec![Node::contents()]).is_ok());
    let filled = Node::new(NodeKind::Contents, paragraph("text").content);
    assert!(build(vec![filled]).is_err());
    let holder = Node::new(NodeKind::Contents, Content::Children([].into()));
    assert!(build(vec![holder]).is_err());
    let levels = |value: serde_json::Value| {
        let node = Node::contents();
        let attributes = node
            .attributes
            .with(attribute::CONTENTS_LEVELS, Some(value));
        Node { attributes, ..node }.contents_levels()
    };
    assert_eq!(Node::contents().contents_levels(), 3);
    let given = [2.into(), 0.into(), 99.into(), "two".into()];
    assert_eq!(given.map(levels), [2, 1, 6, 3]);
}

#[test]
fn the_entries_are_the_headings_with_words() {
    let nodes = vec![
        heading(1, "One  day"),
        paragraph("text"),
        heading(2, ""),
        heading(3, "Deeper"),
        paragraph("Title").styled(StyleRef::Title),
    ];
    let entries = listed(&build(nodes).unwrap());
    assert_eq!(
        entries,
        [(1, "One day".to_owned()), (3, "Deeper".to_owned())]
    );
}

#[test]
fn a_contents_block_is_inserted_and_deleted_as_a_whole() {
    let mut page = Page::of(&["one", "two"]);
    let caret = page.caret(0, 3);
    let after =
        page.change(|document| edit::insert_contents(document, caret, &is_followed_by_body));
    assert_eq!(kinds(&page), [false, true, false]);
    assert_eq!(after, page.caret(2, 0));
    assert!(edit::contents_at(&page.document, page.caret(1, 0)).is_some());
    assert!(edit::contents_at(&page.document, page.caret(0, 0)).is_none());
    for (from, forward) in [
        ((2, 0), false),
        ((0, 3), true),
        ((1, 0), false),
        ((1, 0), true),
    ] {
        let caret = page.caret(from.0, from.1);
        let left = page.after(|document| {
            if forward {
                edit::delete_forward(document, caret, 1)
            } else {
                edit::delete_backward(document, caret, 1)
            }
        });
        assert!(!kinds(&left).contains(&true), "{from:?} {forward}");
    }
}
