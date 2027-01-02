use crate::page::Page;
use crate::sample::{build, marked, paragraph};
use odist_core::edit::{self, ParagraphValue};
use odist_core::style::{
    LineSpacing, LineSpacingRule, ParagraphChanges, Styles, TabKind, TabStop, TabStops,
};
use odist_core::{
    Alignment, CharacterStyleRef, Look, Marks, Node, ResolvedStyles, StyleRef, StyleSheet,
    attribute,
};
use serde_json::{Value, json};
use std::sync::Arc;

fn page_of(nodes: Vec<Node>) -> Page {
    build(nodes).unwrap().into()
}

fn usual_styles() -> Arc<ResolvedStyles> {
    Arc::clone(StyleSheet::default().resolved())
}

fn own(page: &Page, index: usize, name: &str) -> Option<Value> {
    page.block(index).attributes.get(name).cloned()
}

#[test]
fn a_paragraph_stores_only_values_that_differ_from_its_style() {
    let styles = usual_styles();
    let page = page_of(vec![
        paragraph("text"),
        paragraph("quote").styled(StyleRef::Quote),
    ]);
    let quote = styles.paragraph(StyleRef::Quote).space_before;
    let both = page.whole(0, 1);
    let set = |page: &Page, value| {
        page.after(|document| edit::set_paragraph_value(document, both, value, &styles))
    };
    let spaced = set(&page, ParagraphValue::SpaceBefore(quote));
    assert_eq!(own(&spaced, 0, attribute::SPACE_BEFORE), Some(json!(4)));
    assert_eq!(own(&spaced, 1, attribute::SPACE_BEFORE), None);
    let usual = set(&spaced, ParagraphValue::SpaceBefore(0.0));
    assert_eq!(own(&usual, 0, attribute::SPACE_BEFORE), None);
    assert_eq!(own(&usual, 1, attribute::SPACE_BEFORE), Some(json!(0)));
    let hanging = set(&page, ParagraphValue::FirstLineIndent(-18.555));
    let indent = own(&hanging, 0, attribute::FIRST_LINE_INDENT);
    assert_eq!(indent, Some(json!(-18.56)));
}

#[test]
fn another_rule_for_line_spacing_starts_with_a_fitting_value() {
    let styles = usual_styles();
    let page = page_of(vec![paragraph("text")]);
    let all = page.whole(0, 0);
    let set = |page: &Page, value| {
        page.after(|document| edit::set_paragraph_value(document, all, value, &styles))
    };
    let stored = |page: &Page| {
        let mode = own(page, 0, attribute::LINE_SPACING_MODE);
        mode.zip(own(page, 0, attribute::LINE_SPACING))
    };
    let exact = set(
        &page,
        ParagraphValue::LineSpacingRule(LineSpacingRule::Exactly),
    );
    assert_eq!(stored(&exact), Some((json!("exactly"), json!(18))));
    let wider = set(&exact, ParagraphValue::LineSpacing(20.5));
    assert_eq!(stored(&wider), Some((json!("exactly"), json!(20.5))));
    let usual = set(
        &wider,
        ParagraphValue::LineSpacingRule(LineSpacingRule::Proportional),
    );
    assert_eq!(stored(&usual), None);
}

#[test]
fn a_style_matched_to_text_takes_over_its_formatting() {
    let looks = Marks {
        look: Look::ITALIC.with(Look::STRIKETHROUGH),
        font: Some("DejaVu Sans".into()),
        size_tenths: Some(140),
        ..Marks::default()
    };
    let node = marked("text", looks);
    let attributes = node
        .attributes
        .with(attribute::ALIGNMENT, Some(json!("center")))
        .with(attribute::SPACE_BEFORE, Some(json!(10)))
        .with(attribute::LINE_SPACING_MODE, Some(json!("atLeast")))
        .with(attribute::LINE_SPACING, Some(json!(30)));
    let page = page_of(vec![Node { attributes, ..node }]);
    let caret = page.caret(0, 2);
    let look = edit::selected_look(&page.document, caret, &usual_styles()).unwrap();
    assert_eq!((&*look.font_family, look.font_size), ("DejaVu Sans", 14.0));
    assert!(look.italic && !look.bold);
    assert_eq!(look.alignment, Alignment::Center);

    let mut styles = Styles::default();
    assert!(styles.paragraphs.set_look(StyleRef::Heading(3), &look));
    let sheet = StyleSheet::new(styles);
    let matched = sheet.resolved().paragraph(StyleRef::Heading(3));
    assert_eq!(*matched, look);
    let adopted =
        page.after(|document| edit::adopt_style(document, caret, StyleRef::Heading(3), matched));
    let block = adopted.block(0);
    assert_eq!(block.style, StyleRef::Heading(3));
    assert!(block.attributes.is_empty());
    assert_eq!(adopted.runs(0), [(4, Marks::of(Look::STRIKETHROUGH))]);
}

#[test]
fn matching_keeps_what_the_style_does_not_say() {
    let node = marked(
        "text",
        Marks {
            font: Some("Noto Serif".into()),
            style: Some(CharacterStyleRef::Code),
            ..Marks::default()
        },
    );
    let attributes = node
        .attributes
        .with(attribute::SPACE_BEFORE, Some(json!(10)))
        .with(attribute::FIRST_LINE_INDENT, Some(json!(20)));
    let page = page_of(vec![Node { attributes, ..node }]);
    let look = odist_core::style::ParagraphLook {
        space_before: 10.0,
        line_spacing: LineSpacing::starting(LineSpacingRule::Leading, 12.0),
        ..Default::default()
    };
    let caret = page.caret(0, 0);
    let adopted = page.after(|document| edit::adopt_style(document, caret, StyleRef::Body, &look));
    assert_eq!(own(&adopted, 0, attribute::SPACE_BEFORE), None);
    let indent = own(&adopted, 0, attribute::FIRST_LINE_INDENT);
    assert_eq!(indent, Some(json!(20)));
    assert_eq!(adopted.runs(0), page.runs(0));
}

#[test]
fn tab_stops_are_kept_only_where_they_differ_from_the_style() {
    let page = page_of(vec![paragraph("one"), paragraph("two")]);
    let stop = |at, kind| TabStop { at, kind };
    let mut sheet = Styles::default();
    let styled = TabStops::new([stop(72.0, TabKind::Start)]);
    sheet.paragraphs.set_changes(
        StyleRef::Body,
        ParagraphChanges {
            tab_stops: Some(styled.clone()),
            ..ParagraphChanges::default()
        },
    );
    let sheet = StyleSheet::new(sheet);
    let styles = sheet.resolved();
    let both = page.whole(0, 1);
    let change = |page: &Page, change: &dyn Fn(&TabStops) -> TabStops| {
        page.after(|document| edit::change_tab_stops(document, both, styles, change))
    };
    let own = |page: &Page| page.block(1).attributes.get(attribute::TAB_STOPS).cloned();
    let right = stop(300.0, TabKind::End);
    let added = change(&page, &|stops| stops.with(right));
    let written = json!([{"at": 72}, {"at": 300, "kind": "end"}]);
    assert_eq!(own(&added), Some(written));
    let empty = change(&added, &|_| TabStops::default());
    assert_eq!(own(&empty), Some(json!([])));
    let shown = styles.paragraph_of(empty.block(1));
    assert!(shown.tab_stops.all().is_empty());
    let as_styled = change(&added, &|stops| stops.without(300.0));
    assert_eq!(own(&as_styled), None);
}
