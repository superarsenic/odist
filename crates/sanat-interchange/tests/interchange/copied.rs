use crate::documents::{build, paragraph};
use sanat_core::edit::table_from_tabs;
use sanat_core::{Attributes, Look, Marks, Node, StyleRef, StyleSheet, Text, attribute};
use sanat_interchange::{
    Asset, Assets, Cancel, ClipboardContents, CopiedText, Picture, read_fragment, to_json,
};
use serde_json::json;

fn copied(fragment: &sanat_core::Document) -> ClipboardContents {
    let CopiedText { html, text } =
        CopiedText::of(fragment, &StyleSheet::default(), &Assets::new());
    ClipboardContents::new(Some(html), Some(text))
}

fn read(contents: &ClipboardContents) -> sanat_core::Document {
    let read = read_fragment(contents, &Cancel::default());
    read.unwrap().0
}

#[test]
fn copied_text_comes_back_whole_through_its_html() {
    let marks = Marks {
        look: Look::BOLD,
        size_tenths: Some(305),
        ..Marks::default()
    };
    let fragment = build(vec![
        Node {
            style: StyleRef::Heading(2),
            ..paragraph("a \"quoted\" <title> & more")
        },
        Node::paragraph(Text::marked("bold\u{2028}line", marks)),
    ]);
    let contents = copied(&fragment);
    assert_eq!(read(&contents), fragment);
    assert_eq!(
        contents.text.as_deref(),
        Some("a \"quoted\" <title> & more\nbold\nline")
    );
    let html = contents.html.unwrap();
    assert!(html.contains("<h2") && !html.contains("<body"));
}

#[test]
fn pictures_travel_with_the_copied_text() {
    let asset = Asset::image("image/gif", b"GIF89a").unwrap();
    let picture = Picture {
        asset: asset.id(),
        pixel_width: 4,
        pixel_height: 3,
        description: "map".into(),
    };
    let fragment = build(vec![paragraph("one"), picture.to_block()]);
    let assets: Assets = [(asset.id(), asset)].into();
    let CopiedText { html, .. } = CopiedText::of(&fragment, &StyleSheet::default(), &assets);
    let contents = ClipboardContents::new(Some(html), None);
    let found = read_fragment(&contents, &Cancel::default()).unwrap();
    assert_eq!(found, (fragment, assets));
}

#[test]
fn a_single_list_item_is_copied_as_words_and_several_as_a_list() {
    let item = |text| Node {
        attributes: Attributes::default().with(attribute::LIST, Some(json!({"kind": "bullet"}))),
        ..paragraph(text)
    };
    let kept = |nodes| {
        let fragment = read(&copied(&build(nodes)));
        let listed = fragment.blocks().filter(|block| block.list().is_some());
        listed.count()
    };
    assert_eq!(kept(vec![item("one")]), 0);
    assert_eq!(kept(vec![item("one"), item("two")]), 2);
}

#[test]
fn cells_reach_other_programs_as_a_table_and_as_tabbed_text() {
    let contents = copied(&table_from_tabs("a\tb\nc\td").unwrap());
    assert_eq!(contents.text.as_deref(), Some("a\tb\nc\td"));
    assert!(contents.html.unwrap().contains("<table"));
}

#[test]
fn text_of_other_programs_is_read_from_its_html_or_its_lines() {
    let html = ClipboardContents::new(
        Some("<h1 style='font-size:40pt'>title</h1><p>text</p>".into()),
        Some("title\ntext".into()),
    );
    assert!(html.own.is_none());
    let blocks: Vec<_> = read(&html).blocks().map(|block| block.style).collect();
    assert_eq!(blocks, [StyleRef::Heading(1), StyleRef::Body]);
    let lines = ClipboardContents::new(None, Some("one\r\ntwo\r\n".into()));
    assert_eq!(read(&lines).plain_text(), "one\ntwo");
    let nothing = ClipboardContents::new(None, Some("\n".into()));
    assert!(read_fragment(&nothing, &Cancel::default()).is_none());
}

#[test]
fn a_damaged_own_part_leaves_the_html() {
    let whole = copied(&build(vec![paragraph("text")])).html.unwrap();
    let own = to_json(&build(vec![paragraph("text")]), &Assets::new());
    assert!(!own.is_empty());
    let damaged = whole.replacen("content=\"", "content=\"AAAA", 1);
    let contents = ClipboardContents::new(Some(damaged), None);
    assert_eq!(read(&contents).plain_text(), "text");
}

#[test]
fn text_copied_in_a_version_with_the_former_name_comes_back_whole() {
    let fragment = build(vec![paragraph("one"), paragraph("two")]);
    let html = copied(&fragment).html.unwrap();
    let former = html.replace("sanat-fragment", "scribe-fragment");
    assert_ne!(former, html);
    let contents = ClipboardContents::new(Some(former), None);
    assert!(contents.own.is_some());
    assert_eq!(read(&contents), fragment);
}
