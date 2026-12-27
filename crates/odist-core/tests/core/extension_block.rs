use crate::page::Page;
use crate::sample::{build, container, paragraph};
use odist_core::edit::{
    self, BlockField, BlockType, FieldContent, insert_extension_block, remove_extension_block,
};
use odist_core::{
    Document, History, Id, MAX_CONTAINER_DEPTH, Node, NodeKind, Selection, StyleRef, StyleSheet,
    Transaction, attribute,
};
use serde_json::json;

fn field(name: &str, title: &str, content: FieldContent) -> BlockField {
    BlockField {
        name: name.into(),
        title: title.into(),
        content,
    }
}

fn monster() -> BlockType {
    BlockType {
        id: "acme.ttrpg/monster".into(),
        name: "Monster".into(),
        box_style: Some("sidebar".into()),
        fields: vec![
            field("name", "", FieldContent::Text(StyleRef::Heading(3))),
            field(
                "scores",
                "",
                FieldContent::Values(vec!["STR".into(), "DEX".into()]),
            ),
            field("traits", "Traits", FieldContent::Text(StyleRef::Body)),
        ],
    }
}

fn inserted(selection: Selection) -> impl Fn(&Document) -> Transaction {
    move |document| insert_extension_block(document, selection, &monster())
}

fn removed(selection: Selection) -> impl Fn(&Document) -> Transaction {
    move |document| remove_extension_block(document, selection)
}

fn holder(page: &Page, index: usize) -> &Node {
    page.document
        .node(page.block(index).parent.unwrap())
        .unwrap()
}

#[test]
fn a_block_is_inserted_with_its_fields_and_the_caret_in_the_first() {
    let mut page = Page::of(&["before", ""]);
    let after = page.change(inserted(page.caret(1, 0)));
    assert_eq!(page.texts(), ["before", "", "STR", "DEX", "", "", "", ""]);
    assert_eq!(after, page.caret(1, 0));
    assert_eq!(page.block(1).style, StyleRef::Heading(3));
    let name = holder(&page, 1);
    assert!(name.is_field());
    assert_eq!(name.attributes.get("name"), Some(&json!("name")));
    let block = page.document.node(name.parent.unwrap()).unwrap();
    assert_eq!(block.kind, NodeKind::from_name("acme.ttrpg/monster"));
    assert_eq!(block.attributes.get("kind"), Some(&json!("sidebar")));
    assert_eq!(block.children().len(), 3);
    assert_eq!(page.block(7).parent, None);
    let table = page.document.table_at(page.block(2).id).unwrap();
    assert_eq!((table.header_row_count(), table.row_count()), (1, 2));
    assert!(holder(&page, 6).is_field());
}

#[test]
fn only_a_block_of_an_extension_is_removed_with_all_its_text() {
    let page = Page::of(&["before", "after"]);
    page.assert_unchanged_by(removed(page.caret(0, 0)));
    let boxed = page.after(|document| {
        edit::toggle_callout(
            document,
            page.caret(0, 0),
            odist_core::style::BoxStyleRef::Note,
        )
    });
    boxed.assert_unchanged_by(removed(boxed.caret(0, 0)));
    let mut with_block = page.after(inserted(page.caret(0, 3)));
    let inside = with_block.caret(3, 0);
    let after = with_block.change(removed(inside));
    assert_eq!(with_block.texts(), ["before", "after"]);
    assert_eq!(after, with_block.caret(1, 0));
    let mut alone = Page::of(&[""]);
    alone.change(inserted(alone.caret(0, 0)));
    while edit::extension_block_around(&alone.document, alone.caret(1, 0)).is_some() {
        alone.change(removed(alone.caret(1, 0)));
    }
    assert!(alone.texts().iter().all(|text| text.is_empty()));
}

#[test]
fn a_block_that_would_be_nested_too_deeply_is_refused() {
    let mut nodes = vec![container(NodeKind::Callout)];
    for _ in 1..MAX_CONTAINER_DEPTH - 3 {
        let parent = nodes.last().unwrap().id;
        nodes.push(container(NodeKind::Callout).inside(parent));
    }
    let innermost = nodes.last().unwrap().id;
    nodes.push(paragraph("deep").inside(innermost));
    let page = Page::from(build(nodes).unwrap());
    assert!(edit::can_hold_table(&page.document, page.caret(0, 0)));
    page.assert_unchanged_by(inserted(page.caret(0, 0)));
}

#[test]
fn the_label_is_the_title_and_a_group_without_a_title_has_no_frame() {
    let page = Page::of(&["", ""]);
    let page = page.after(inserted(page.caret(0, 0)));
    let sheet = StyleSheet::default();
    let label = |node: &Node| sheet.resolved().callout(node).label;
    let traits = page.block(page.texts().len() - 2);
    let field = page.document.node(traits.parent.unwrap()).unwrap();
    assert_eq!(label(field).as_deref(), Some("Traits"));
    let block = page.document.node(field.parent.unwrap()).unwrap();
    assert_eq!(label(block).as_deref(), Some("Monster"));
    assert!(block.is_framed() && field.is_framed());
    let first = page.document.node(block.children()[0]).unwrap();
    assert_eq!(label(first), None);
    let plain = Node {
        attributes: block.attributes.with(attribute::CALLOUT_TITLE, None),
        ..block.as_ref().clone()
    };
    assert!(!plain.is_framed());
}

#[test]
fn inserting_and_removing_can_be_undone() {
    let page = Page::of(&["text", "more"]);
    let mut history = History::new(page.document.clone(), Id::generate(), Id::generate());
    history
        .commit(inserted(page.caret(0, 2))(&page.document))
        .unwrap();
    let inside = Page::from(history.document().clone());
    history
        .commit(removed(inside.caret(2, 0))(&inside.document))
        .unwrap();
    while history.can_undo() {
        history.undo(0).unwrap();
    }
    assert_eq!(history.document(), &page.document);
}
