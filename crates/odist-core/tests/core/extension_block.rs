use crate::page::Page;
use crate::sample::{build, container, paragraph};
use odist_core::edit::{self, insert_extension_block, place_after_field, remove_extension_block};
use odist_core::style::{BlockField, BlockType, BoxStyleRef, FieldContent, Styles};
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
        box_style: Some(BoxStyleRef::Sidebar),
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
    let boxed =
        page.after(|document| edit::toggle_callout(document, page.caret(0, 0), BoxStyleRef::Note));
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

#[test]
fn the_place_after_a_field_is_the_first_value_of_the_next() {
    let page = Page::of(&["", "after"]);
    let page = page.after(inserted(page.caret(0, 0)));
    let after = |index: usize| place_after_field(&page.document, page.block(index).id);
    assert_eq!(page.texts()[2..4], ["STR", "DEX"]);
    assert_eq!(after(1), Some(page.at(4, 0)));
    assert_eq!(after(5), Some(page.at(6, 0)));
    assert_eq!(after(6), Some(page.at(7, 0)));
    assert_eq!(after(7), None);
}

fn typed(page: &mut Page, index: usize, text: &str) {
    let selection = page.caret(index, 0);
    page.change(|document| {
        edit::replace_text(
            document,
            selection,
            &[edit::TextReplacement {
                node: selection.caret.node,
                from: selection.caret.offset,
                to: selection.caret.offset,
                text: text.into(),
            }],
        )
    });
}

fn filled() -> Page {
    let mut page = Page::of(&["", "after"]);
    page.change(inserted(page.caret(0, 0)));
    for (index, text) in [(1, "Goblin"), (4, "8"), (5, "14"), (6, "Sneaky")] {
        typed(&mut page, index, text);
    }
    page
}

fn restyled(page: &Page, kind: &BlockType) -> Page {
    page.after(|document| edit::restyle_extension_block(document, page.caret(1, 0), kind))
}

fn values(titles: &[&str]) -> FieldContent {
    FieldContent::Values(titles.iter().map(|title| (*title).into()).collect())
}

#[test]
fn a_block_takes_another_style_and_keeps_what_was_written() {
    let page = filled();
    let mut kind = monster();
    kind.id = "user.x/block".into();
    kind.name = "Creature".into();
    kind.fields.swap(0, 1);
    kind.fields[0].content = values(&["DEX", "LUCK", "STR"]);
    kind.fields[2].title = "Habits".into();
    kind.fields
        .push(field("loot", "Loot", FieldContent::Text(StyleRef::Quote)));
    let page = restyled(&page, &kind);
    let expected = [
        "", "DEX", "LUCK", "STR", "14", "", "8", "Goblin", "Sneaky", "", "after",
    ];
    assert_eq!(page.texts(), expected);
    let block = holder(&page, 7).parent.unwrap();
    let block = page.document.node(block).unwrap();
    assert_eq!(block.kind, NodeKind::from_name("user.x/block"));
    assert_eq!(block.attributes.get("title"), Some(&json!("Creature")));
    assert_eq!(
        holder(&page, 8).attributes.get("title"),
        Some(&json!("Habits"))
    );
    assert_eq!(page.block(9).style, StyleRef::Quote);
    let again = restyled(&page, &kind);
    assert_eq!(again.texts(), page.texts());
}

#[test]
fn a_style_without_a_field_drops_it_only_when_it_is_empty() {
    let page = filled();
    let mut kind = monster();
    kind.fields.truncate(1);
    let kept = restyled(&page, &kind);
    assert_eq!(kept.texts(), page.texts());
    let mut empty = Page::of(&["", "after"]);
    empty.change(inserted(empty.caret(0, 0)));
    assert_eq!(restyled(&empty, &kind).texts(), ["", "", "after"]);
}

#[test]
fn values_are_renamed_but_never_lost() {
    let page = filled();
    let mut kind = monster();
    kind.fields[1].content = values(&["Strength", "DEX"]);
    let renamed = restyled(&page, &kind);
    let expected = [
        "", "Goblin", "Strength", "DEX", "8", "14", "Sneaky", "after",
    ];
    assert_eq!(renamed.texts(), expected);
    kind.fields[1].content = values(&["DEX"]);
    assert_eq!(restyled(&page, &kind).texts(), page.texts());
    kind.fields[1].content = FieldContent::Text(StyleRef::Body);
    let as_text = restyled(&page, &kind);
    let expected = ["", "Goblin", "", "Sneaky", "STR", "DEX", "8", "14", "after"];
    assert_eq!(as_text.texts(), expected);
}

#[test]
fn block_styles_are_kept_with_the_other_styles() {
    let mut styles = Styles::default();
    let own = monster().as_own();
    styles.blocks.put(own.clone());
    styles.blocks.put(monster().as_own());
    let names: Vec<&str> = styles.blocks.iter().map(|block| &*block.name).collect();
    assert_eq!(names, ["Monster", "Monster 2"]);
    assert_eq!(Styles::from_json(&styles.to_json()), styles);
    assert_eq!(Styles::from_settings(&styles.to_settings()), styles);
    assert_eq!(styles.blocks.get(&own.id), Some(&own));
    assert_eq!(&*own.free_field_name(), "field-1");
    styles.blocks.remove(&own.id);
    assert_eq!(styles.blocks.iter().count(), 1);
}

#[test]
fn the_sample_of_a_block_shows_every_field_with_words_in_its_texts() {
    let sample = edit::sample_of_block(&monster()).unwrap();
    let texts = sample.blocks().filter_map(|block| block.text());
    let texts: Vec<&str> = texts.map(|text| text.as_str()).collect();
    assert_eq!(texts, ["Text", "STR", "DEX", "", "", "Text"]);
}
