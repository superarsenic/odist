use crate::page::Page;
use crate::sample::{build, container, custom, everything, image, marked, paragraph};
use scribe_core::edit::{self, TextReplacement, is_followed_by_body};
use scribe_core::{
    Alignment, AnnotationMark, AnnotationRole, AnnotationSet, CharOffset, Document, Id, LINE_BREAK,
    ListItem, ListKind, Look, Marks, Node, NodeKind, ParagraphBreak, Position, Selection, StyleRef,
    Text, Transaction, UndoGrouping, attribute,
};
use serde_json::json;
use std::sync::Arc;

fn typed(selection: Selection, text: &str) -> impl Fn(&Document) -> Transaction {
    move |document| edit::insert_text(document, selection, text)
}

fn split(selection: Selection) -> impl Fn(&Document) -> Transaction {
    move |document| edit::split_paragraph(document, selection, &is_followed_by_body)
}

fn enter(selection: Selection) -> impl Fn(&Document) -> Transaction {
    move |document| edit::break_paragraph(document, selection, &is_followed_by_body)
}

fn backspace(selection: Selection) -> impl Fn(&Document) -> Transaction {
    move |document| edit::delete_backward(document, selection, 1)
}

fn delete(selection: Selection) -> impl Fn(&Document) -> Transaction {
    move |document| edit::delete_forward(document, selection, 1)
}

fn deleted(selection: Selection) -> impl Fn(&Document) -> Transaction {
    move |document| edit::delete_selection(document, selection)
}

fn toggled(selection: Selection, look: Look) -> impl Fn(&Document) -> Transaction {
    move |document| edit::toggle_look(document, selection, look)
}

fn restyled(selection: Selection, style: StyleRef) -> impl Fn(&Document) -> Transaction {
    move |document| edit::set_style(document, selection, style)
}

fn aligned(selection: Selection, alignment: Alignment) -> impl Fn(&Document) -> Transaction {
    move |document| edit::set_alignment(document, selection, alignment)
}

fn in_columns(selection: Selection, columns: Option<u8>) -> impl Fn(&Document) -> Transaction {
    move |document| edit::set_text_columns(document, selection, columns)
}

fn with_attribute(node: Node, name: &str, value: serde_json::Value) -> Node {
    Node {
        attributes: node.attributes.with(name, Some(value)),
        ..node
    }
}

fn broken(node: Node) -> Node {
    with_attribute(node, attribute::BREAK, ParagraphBreak::Page.name().into())
}

fn item(text: &str, list: ListItem) -> Node {
    with_attribute(paragraph(text), attribute::LIST, list.to_attribute())
}

fn page_of(nodes: Vec<Node>) -> Page {
    build(nodes).unwrap().into()
}

fn boxed(texts: &[&str], first: usize, last: usize) -> Page {
    let callout = container(NodeKind::Callout);
    let mut nodes = Vec::new();
    for (index, text) in texts.iter().enumerate() {
        let is_inside = (first..=last).contains(&index);
        if index == first {
            nodes.push(callout.clone());
        }
        nodes.push(paragraph(text).inside(is_inside.then_some(callout.id)));
    }
    page_of(nodes)
}

fn boxes(page: &Page) -> Vec<bool> {
    let is_boxed = |node: &Arc<Node>| {
        page.document
            .ancestors(node.id)
            .any(|holder| holder.kind == NodeKind::Callout)
    };
    page.document.blocks().map(is_boxed).collect()
}

fn container_count(page: &Page) -> usize {
    page.document.node_count() - page.document.block_count()
}

fn linked() -> Page {
    let link = Marks {
        link: Some("https://example.org".into()),
        ..Marks::default()
    };
    let text = Text::plain("See ")
        .joined(&Text::marked("the map", link))
        .joined(&Text::plain(" now"));
    page_of(vec![Node::paragraph(text)])
}

fn linked_part(page: &Page) -> String {
    let text = page.block(0).text().unwrap();
    let is_linked = |at: usize| {
        let marks = text.marks_at(CharOffset(u32::try_from(at).unwrap()));
        marks.unwrap().link.is_some()
    };
    text.as_str()
        .chars()
        .enumerate()
        .map(|(at, character)| if is_linked(at) { character } else { '-' })
        .collect()
}

fn annotated(text: &str, role: AnnotationRole) -> (Page, AnnotationSet) {
    let mark = AnnotationMark {
        annotation: Id::generate(),
        role,
    };
    let set = AnnotationSet::from_iter([mark]);
    let range = Marks {
        annotations: set.clone(),
        ..Marks::default()
    };
    let (before, rest) = text.split_once('[').unwrap();
    let (inside, after) = rest.split_once(']').unwrap();
    let text = Text::plain(before)
        .joined(&Text::marked(inside, range))
        .joined(&Text::plain(after));
    (page_of(vec![Node::paragraph(text)]), set)
}

fn covered(page: &Page, set: &AnnotationSet) -> String {
    let id = set[0].annotation;
    let mut found = String::new();
    for node in page.document.blocks() {
        let Some(text) = node.text() else { continue };
        for (at, character) in text.as_str().chars().enumerate() {
            let marks = text.marks_at(CharOffset(u32::try_from(at).unwrap()));
            if marks.unwrap().annotations.holds(id) {
                found.push(character);
            }
        }
    }
    found
}

fn plain() -> impl Fn(&Node, &Marks) -> Marks {
    |_, _| Marks::default()
}

#[test]
fn typing_inserts_at_the_caret_and_moves_it() {
    let mut page = Page::of(&["held"]);
    let transaction = edit::insert_text(&page.document, page.caret(0, 3), "l");
    assert_eq!(transaction.grouping, UndoGrouping::Typing);
    assert_eq!(transaction.selection_before, Some(page.caret(0, 3)));
    assert_eq!(page.change(typed(page.caret(0, 3), "l")), page.caret(0, 4));
    assert_eq!(page.texts(), ["helld"]);
}

#[test]
fn typing_over_several_paragraphs_replaces_them_and_joins_the_ends() {
    let mut page = Page::of(&["one two", "middle", "three four"]);
    let first = page.block(0).id;
    let caret = page.change(typed(page.between((2, 6), (0, 4)), "X"));
    assert_eq!(page.texts(), ["one Xfour"]);
    assert_eq!(caret, Selection::at(Position::new(first, 5)));
}

#[test]
fn several_lines_become_paragraphs() {
    let mut page = Page::of(&["ab"]);
    let transaction = edit::insert_text(&page.document, page.caret(0, 1), "1\n2\n3");
    assert_eq!(transaction.grouping, UndoGrouping::Separate);
    let caret = page.change(|_| transaction);
    assert_eq!(page.texts(), ["a1", "2", "3b"]);
    assert_eq!(caret, page.caret(2, 1));
}

#[test]
fn a_line_break_stays_in_the_paragraph() {
    let mut page = Page::of(&["ab"]);
    let bold = Marks::of(Look::BOLD);
    let selection = page.caret(0, 1);
    let caret = page.change(|document| edit::insert_line_break(document, selection, &bold));
    assert_eq!(page.texts(), [format!("a{LINE_BREAK}b")]);
    assert_eq!(caret, page.caret(0, 2));
    let looks = [(1, Look::default()), (1, Look::BOLD), (1, Look::default())];
    assert_eq!(page.looks(0), looks);
}

#[test]
fn a_selection_outside_the_document_changes_nothing() {
    let page = Page::of(&["ab"]);
    let beyond = page.caret(0, 0).caret.node;
    let elsewhere = [Position::new(beyond, 3), Position::new(Id::generate(), 0)];
    for position in elsewhere {
        let selection = Selection::at(position);
        page.assert_unchanged_by(typed(selection, "x"));
        page.assert_unchanged_by(split(selection));
        page.assert_unchanged_by(enter(selection));
        page.assert_unchanged_by(backspace(selection));
        page.assert_unchanged_by(delete(selection));
        page.assert_unchanged_by(deleted(selection));
        page.assert_unchanged_by(toggled(selection, Look::BOLD));
        page.assert_unchanged_by(restyled(selection, StyleRef::Title));
    }
}

#[test]
fn enter_splits_a_paragraph_and_the_first_part_keeps_its_id() {
    let mut page = Page::of(&["hello world"]);
    let first = page.block(0).id;
    let caret = page.change(split(page.caret(0, 5)));
    assert_eq!(page.texts(), ["hello", " world"]);
    assert_eq!(page.block(0).id, first);
    assert_eq!(caret, page.caret(1, 0));
}

#[test]
fn enter_at_the_end_of_a_heading_starts_body_text() {
    let page = page_of(vec![paragraph("Title").styled(StyleRef::Heading(1))]);
    let end = page.after(split(page.caret(0, 5)));
    assert_eq!(end.block(1).style, StyleRef::Body);
    let middle = page.after(split(page.caret(0, 2)));
    assert_eq!(middle.block(1).style, StyleRef::Heading(1));
}

#[test]
fn enter_keeps_the_alignment_except_after_a_title() {
    let mut page = page_of(vec![
        paragraph("Body"),
        paragraph("Title").styled(StyleRef::Title),
    ]);
    page.change(aligned(page.whole(0, 1), Alignment::Center));
    let in_body = page.after(split(page.caret(0, 4)));
    assert_eq!(in_body.block(1).alignment(), Alignment::Center);
    let after_title = page.after(split(page.caret(1, 5)));
    assert_eq!(after_title.block(2).style, StyleRef::Body);
    assert_eq!(after_title.block(2).alignment(), Alignment::Start);
    let in_title = page.after(split(page.caret(1, 2)));
    assert_eq!(in_title.block(2).style, StyleRef::Title);
    assert_eq!(in_title.block(2).alignment(), Alignment::Center);
}

#[test]
fn enter_keeps_the_break_and_unknown_attributes_on_the_first_part() {
    let first = with_attribute(broken(paragraph("two words")), "acme.key", json!(1));
    let first = with_attribute(first, attribute::SPACE_AFTER, json!(12));
    let page = page_of(vec![paragraph("one"), first]);
    let page = page.after(split(page.caret(1, 3)));
    assert_eq!(page.block(1).own_break(), Some(ParagraphBreak::Page));
    assert!(page.block(1).attributes.get("acme.key").is_some());
    let next = &page.block(2).attributes;
    let names: Vec<&str> = next.iter().map(|(name, _)| name).collect();
    assert_eq!(names, [attribute::SPACE_AFTER]);
}

#[test]
fn backspace_deletes_a_grapheme_then_joins_paragraphs() {
    let page = Page::of(&["ab", "e\u{301}c"]);
    let accent = edit::delete_backward(&page.document, page.caret(1, 2), 2);
    assert_eq!(accent.grouping, UndoGrouping::Backspace);
    assert_eq!(page.after(|_| accent).texts(), ["ab", "c"]);
    let mut joined = page.clone();
    let caret = joined.change(backspace(page.caret(1, 0)));
    assert_eq!(joined.texts(), ["abe\u{301}c"]);
    assert_eq!(caret, joined.caret(0, 2));
    page.assert_unchanged_by(backspace(page.caret(0, 0)));
}

#[test]
fn backspace_at_the_start_of_a_heading_makes_it_body_text_first() {
    for style in [StyleRef::Heading(2), StyleRef::Title] {
        let mut page = page_of(vec![paragraph("intro"), paragraph("Title").styled(style)]);
        page.change(backspace(page.caret(1, 0)));
        assert_eq!(page.block(1).style, StyleRef::Body);
        page.change(backspace(page.caret(1, 0)));
        assert_eq!(page.texts(), ["introTitle"]);
    }
}

#[test]
fn delete_at_the_end_of_a_paragraph_pulls_the_next_one_in() {
    let page = Page::of(&["ab", "cd"]);
    assert_eq!(page.after(delete(page.caret(0, 2))).texts(), ["abcd"]);
    let single = edit::delete_forward(&page.document, page.caret(0, 0), 1);
    assert_eq!(single.grouping, UndoGrouping::ForwardDelete);
    assert_eq!(page.after(|_| single).texts(), ["b", "cd"]);
    page.assert_unchanged_by(delete(page.caret(1, 2)));
}

#[test]
fn a_style_applies_to_every_selected_paragraph() {
    let mut page = Page::of(&["a", "b", "c"]);
    let selection = page.between((1, 1), (0, 0));
    let after = page.change(restyled(selection, StyleRef::Heading(3)));
    assert_eq!(after, selection);
    let styles: Vec<StyleRef> = page.document.blocks().map(|node| node.style).collect();
    let heading = StyleRef::Heading(3);
    assert_eq!(styles, [heading, heading, StyleRef::Body]);
    page.assert_unchanged_by(restyled(selection, heading));
}

#[test]
fn an_alignment_applies_to_every_selected_paragraph() {
    let mut page = Page::of(&["one", "two", "three"]);
    let selection = page.between((0, 1), (1, 1));
    page.change(aligned(selection, Alignment::End));
    let alignments: Vec<Alignment> = page
        .document
        .blocks()
        .map(|node| node.alignment())
        .collect();
    assert_eq!(
        alignments,
        [Alignment::End, Alignment::End, Alignment::Start]
    );
    page.assert_unchanged_by(aligned(selection, Alignment::End));
    page.change(aligned(selection, Alignment::Start));
    assert!(page.block(0).attributes.is_empty());
}

#[test]
fn a_paragraph_stores_only_an_alignment_that_differs_from_its_style() {
    let page = page_of(vec![
        paragraph("text"),
        paragraph("title").styled(StyleRef::Title),
    ]);
    let styled = |style| match style {
        StyleRef::Title => Alignment::Center,
        _ => Alignment::Start,
    };
    let aligned = |page: &Page, alignment| {
        let both = page.whole(0, 1);
        page.after(|document| edit::set_shown_alignment(document, both, alignment, &styled))
    };
    let own = |page: &Page| [0, 1].map(|index| page.block(index).alignment());
    let centred = aligned(&page, Alignment::Center);
    assert_eq!(own(&centred), [Alignment::Center, Alignment::Start]);
    let started = aligned(&centred, Alignment::Start);
    assert_eq!(own(&started), [Alignment::Start, Alignment::ExplicitStart]);
    let ended = aligned(&started, Alignment::End);
    assert_eq!(own(&ended), [Alignment::End; 2]);
}

#[test]
fn a_paragraph_stores_only_a_bond_with_the_next_one_that_differs_from_its_style() {
    let page = page_of(vec![
        paragraph("text"),
        paragraph("title").styled(StyleRef::Title),
    ]);
    let styled = |style| style == StyleRef::Title;
    let both = page.whole(0, 1);
    let own = |page: &Page| {
        [0, 1].map(|index| {
            let attributes = &page.block(index).attributes;
            attributes.get(attribute::KEEP_WITH_NEXT).cloned()
        })
    };
    let kept = page.after(|document| edit::keep_with_next(document, both, true, &styled));
    assert_eq!(own(&kept), [Some(json!(true)), None]);
    let free = kept.after(|document| edit::keep_with_next(document, both, false, &styled));
    assert_eq!(own(&free), [None, Some(json!(false))]);
}

#[test]
fn clearing_the_format_of_paragraphs_removes_only_spacing_and_indents() {
    let formatted = attribute::PARAGRAPH_FORMAT
        .iter()
        .zip([
            json!(12),
            json!(3),
            json!(36),
            json!(18),
            json!(-18),
            json!(14),
            json!("atLeast"),
            json!(true),
        ])
        .fold(paragraph("one"), |node, (name, value)| {
            with_attribute(node, name, value)
        });
    let centred = with_attribute(formatted, attribute::ALIGNMENT, json!("center"));
    let page = page_of(vec![centred, paragraph("two")]);
    let all = page.whole(0, 1);
    let cleared = page.after(|document| edit::clear_paragraph_format(document, all));
    let attributes = &cleared.block(0).attributes;
    for name in attribute::PARAGRAPH_FORMAT {
        assert_eq!(attributes.get(name), None, "{name}");
    }
    assert_eq!(cleared.block(0).alignment(), Alignment::Center);
    cleared.assert_unchanged_by(|document| edit::clear_paragraph_format(document, all));
}

#[test]
fn indenting_moves_list_items_by_level_and_other_paragraphs_by_steps() {
    let page = page_of(vec![
        item("item", ListItem::new(ListKind::Bullet, 0)),
        paragraph("text"),
        paragraph("quote").styled(StyleRef::Quote),
    ]);
    let indented = |style| if style == StyleRef::Quote { 24.0 } else { 0.0 };
    let moved = |page: &Page, steps: i32| {
        let all = page.whole(0, 2);
        page.after(|document| edit::change_indent(document, all, steps, &indented))
    };
    let own = |page: &Page, index: usize| {
        let attributes = &page.block(index).attributes;
        attributes.get(attribute::INDENT_START).cloned()
    };
    let level = |page: &Page| page.block(0).list().map(|item| item.level);
    let once = moved(&page, 1);
    assert_eq!(level(&once), Some(1));
    let step = Some(json!(36));
    assert_eq!(
        [0, 1, 2].map(|index| own(&once, index)),
        [None, step.clone(), step]
    );
    let back = moved(&once, -1);
    assert_eq!(level(&back), Some(0));
    assert_eq!(
        [1, 2].map(|index| own(&back, index)),
        [None, Some(json!(0))]
    );
    back.assert_unchanged_by(|document| {
        edit::change_indent(document, back.caret(1, 0), -1, &indented)
    });
    let far = moved(&page, 100);
    assert_eq!(level(&far), Some(8));
    assert_eq!(own(&far, 1), Some(json!(288)));
}

#[test]
fn paragraphs_boxes_and_tables_have_their_own_number_of_columns() {
    let mut page: Page = everything().into();
    let columns =
        |page: &Page, index: usize| edit::text_columns_of(&page.document, page.block(index).id);
    page.change(in_columns(page.whole(0, 0), Some(2)));
    assert_eq!(columns(&page, 0), Some(2));
    page.change(split(page.caret(0, 2)));
    assert_eq!(columns(&page, 1), Some(2));
    page.change(in_columns(page.caret(3, 0), Some(3)));
    assert_eq!([2, 3].map(|index| columns(&page, index)), [Some(3); 2]);
    page.change(in_columns(page.caret(6, 0), Some(1)));
    assert_eq!([5, 6].map(|index| columns(&page, index)), [Some(1); 2]);
    assert_eq!(page.block(6).columns(), None);
    page.change(in_columns(page.caret(5, 0), None));
    assert_eq!(columns(&page, 6), None);
    page.change(in_columns(page.caret(7, 0), Some(2)));
    assert_eq!(columns(&page, 7), Some(2));
    page.assert_unchanged_by(in_columns(page.caret(10, 0), Some(2)));
}

#[test]
fn removing_paragraphs_leaves_their_neighbours_alone() {
    let mut page = page_of(vec![
        paragraph("Title").styled(StyleRef::Heading(1)),
        paragraph("one"),
        paragraph("two"),
        paragraph("three").styled(StyleRef::Heading(2)),
    ]);
    let last = page.block(3).clone();
    let (first_id, last_id) = (page.block(1).id, page.block(2).id);
    let selection = page.caret(1, 1);
    let caret = page.change(|document| edit::remove_blocks(document, selection, first_id, last_id));
    assert_eq!(page.texts(), ["Title", "three"]);
    assert_eq!(page.block(1), &last);
    assert_eq!(caret, page.caret(1, 0));
}

fn without_blocks(page: &Page, first: usize, last: usize) -> (Page, Selection) {
    let (first, last) = (page.block(first).id, page.block(last).id);
    let mut page = page.clone();
    let selection = page.caret(0, 0);
    let caret = page.change(|document| edit::remove_blocks(document, selection, first, last));
    (page, caret)
}

#[test]
fn removing_the_last_paragraphs_puts_the_caret_on_the_one_before() {
    let (page, caret) = without_blocks(&Page::of(&["a", "b", "c"]), 1, 2);
    assert_eq!(page.texts(), ["a"]);
    assert_eq!(caret, page.caret(0, 0));
}

#[test]
fn removing_everything_leaves_one_empty_paragraph() {
    let heading = with_attribute(paragraph("Heading"), attribute::ALIGNMENT, json!("end"));
    let page = page_of(vec![
        heading.styled(StyleRef::Heading(1)),
        paragraph("text"),
    ]);
    let (page, _) = without_blocks(&page, 0, 1);
    assert_eq!(page.texts(), [""]);
    assert_eq!(page.block(0).style, StyleRef::Body);
    assert!(page.block(0).attributes.is_empty());
}

#[test]
fn blocks_are_inserted_in_order() {
    let page = Page::of(&["first", "last"]);
    let new = [paragraph("A").styled(StyleRef::Heading(2)), paragraph("B")];
    let first = page.block(0).id;
    let mut after = page.clone();
    let selection = page.caret(0, 0);
    let caret = after
        .change(|document| edit::insert_blocks(document, selection, Some(first), new.to_vec()));
    assert_eq!(after.texts(), ["first", "A", "B", "last"]);
    assert_eq!(after.block(1), &new[0]);
    assert_eq!(caret, after.caret(1, 0));
    let start = page.after(|document| edit::insert_blocks(document, selection, None, new.to_vec()));
    assert_eq!(start.texts(), ["A", "B", "first", "last"]);
}

#[test]
fn inserted_blocks_go_where_the_caret_is_and_leave_breaks_outside() {
    let page = boxed(&["one", "two", "three"], 1, 1);
    let inserted = |caret: usize, after: usize| {
        let selection = page.caret(caret, 0);
        let after = page.block(after).id;
        let new = vec![broken(paragraph("new"))];
        page.after(|document| edit::insert_blocks(document, selection, Some(after), new))
    };
    let inside = inserted(1, 1);
    assert_eq!(boxes(&inside), [false, true, true, false]);
    assert_eq!(inside.block(2).own_break(), None);
    let outside = inserted(2, 1);
    assert_eq!(boxes(&outside), [false, true, false, false]);
    assert_eq!(outside.block(2).own_break(), Some(ParagraphBreak::Page));
}

#[test]
fn transactions_are_chained_into_one_step() {
    let mut page = Page::of(&["ab"]);
    let first = edit::insert_text(&page.document, page.caret(0, 2), "c");
    let middle = page.after(|_| first.clone());
    let second = edit::insert_text(&middle.document, page.caret(0, 3), "d");
    let both = first.followed_by(second);
    assert_eq!(both.selection_before, Some(page.caret(0, 2)));
    let caret = page.change(|_| both);
    assert_eq!(page.texts(), ["abcd"]);
    assert_eq!(caret, page.caret(0, 4));
}

fn replacement(page: &Page, index: usize, from: u32, to: u32, text: &str) -> TextReplacement {
    TextReplacement {
        node: page.block(index).id,
        from: CharOffset(from),
        to: CharOffset(to),
        text: text.into(),
    }
}

#[test]
fn replacing_text_keeps_its_look_and_maps_the_caret() {
    let mut page = Page::of(&["one cat, two cats", "no match", "cat"]);
    page.change(toggled(page.between((0, 4), (0, 7)), Look::BOLD));
    let replacements = [
        replacement(&page, 0, 4, 7, "tiger"),
        replacement(&page, 0, 13, 16, "tiger"),
        replacement(&page, 2, 0, 3, ""),
    ];
    let selection = page.caret(0, 17);
    let caret = page.change(|document| edit::replace_text(document, selection, &replacements));
    assert_eq!(page.texts(), ["one tiger, two tigers", "no match", ""]);
    let looks = [(4, Look::default()), (5, Look::BOLD), (12, Look::default())];
    assert_eq!(page.looks(0), looks);
    assert_eq!(caret, page.caret(0, 21));
}

#[test]
fn replacing_text_with_itself_or_out_of_range_changes_nothing() {
    let page = Page::of(&["same"]);
    let replacements = [
        replacement(&page, 0, 0, 4, "same"),
        replacement(&page, 0, 3, 9, "x"),
    ];
    page.assert_unchanged_by(|document| {
        edit::replace_text(document, page.caret(0, 0), &replacements)
    });
}

#[test]
fn object_characters_without_an_object_are_left_out() {
    let page = Page::of(&["ab"]);
    assert_eq!(
        page.after(typed(page.caret(0, 1), "x\u{FFFC}y")).texts(),
        ["axyb"]
    );
    let new = [replacement(&page, 0, 0, 1, "\u{FFFC}z")];
    let replaced = page.after(|document| edit::replace_text(document, page.caret(0, 0), &new));
    assert_eq!(replaced.texts(), ["zb"]);
}

#[test]
fn a_look_is_switched_on_and_off() {
    let mut page = Page::of(&["hello world"]);
    let original = page.document.clone();
    let selection = page.between((0, 6), (0, 11));
    assert_eq!(page.change(toggled(selection, Look::BOLD)), selection);
    assert_eq!(page.looks(0), [(6, Look::default()), (5, Look::BOLD)]);
    page.change(toggled(selection, Look::BOLD));
    assert_eq!(page.document, original);
}

#[test]
fn a_look_that_covers_a_part_is_first_applied_everywhere() {
    let mut page = Page::of(&["abcdef"]);
    page.change(toggled(page.between((0, 0), (0, 3)), Look::ITALIC));
    let partly = page.between((0, 2), (0, 6));
    assert!(edit::common_marks(&page.document, partly).look.is_empty());
    page.change(toggled(partly, Look::ITALIC));
    assert_eq!(page.looks(0), [(6, Look::ITALIC)]);
    let middle = page.between((0, 1), (0, 5));
    page.change(toggled(middle, Look::BOLD));
    let both = Look::BOLD | Look::ITALIC;
    assert_eq!(
        page.looks(0),
        [(1, Look::ITALIC), (4, both), (1, Look::ITALIC)]
    );
    assert_eq!(edit::common_marks(&page.document, middle), Marks::of(both));
}

#[test]
fn a_look_spans_several_paragraphs() {
    let mut page = Page::of(&["one", "", "three"]);
    let transaction = edit::toggle_look(
        &page.document,
        page.between((0, 1), (2, 2)),
        Look::UNDERLINE,
    );
    assert_eq!(transaction.operations.len(), 2);
    page.change(|_| transaction);
    assert_eq!(page.looks(0), [(1, Look::default()), (2, Look::UNDERLINE)]);
    assert_eq!(page.looks(2), [(2, Look::UNDERLINE), (3, Look::default())]);
}

#[test]
fn typed_text_continues_the_look_before_the_caret() {
    let mut page = Page::of(&["ab"]);
    page.change(toggled(page.between((0, 1), (0, 2)), Look::BOLD));
    page.change(typed(page.caret(0, 2), "cd"));
    assert_eq!(page.looks(0), [(1, Look::default()), (3, Look::BOLD)]);
    page.change(typed(page.caret(0, 1), "x"));
    assert_eq!(page.looks(0), [(2, Look::default()), (3, Look::BOLD)]);
    let start = page.caret(0, 0);
    assert_eq!(edit::typing_marks(&page.document, start), Marks::default());
    let italic = Marks::of(Look::ITALIC);
    page.change(|document| edit::insert_marked_text(document, start, "I", &italic));
    assert_eq!(page.looks(0)[0], (1, Look::ITALIC));
}

#[test]
fn a_look_follows_text_through_splits_joins_and_deletions() {
    let mut page = Page::of(&["plain bold"]);
    page.change(toggled(page.between((0, 6), (0, 10)), Look::BOLD));
    page.change(split(page.caret(0, 8)));
    assert_eq!(page.looks(0), [(6, Look::default()), (2, Look::BOLD)]);
    assert_eq!(page.looks(1), [(2, Look::BOLD)]);
    page.change(backspace(page.caret(1, 0)));
    assert_eq!(page.looks(0), [(6, Look::default()), (4, Look::BOLD)]);
    page.change(deleted(page.between((0, 4), (0, 8))));
    assert_eq!(page.texts(), ["plaild"]);
    assert_eq!(page.looks(0), [(4, Look::default()), (2, Look::BOLD)]);
}

#[test]
fn text_typed_inside_a_link_belongs_to_it_but_not_at_its_ends() {
    let page = linked();
    let typed_over =
        |from: u32, to: u32| linked_part(&page.after(typed(page.between((0, from), (0, to)), "X")));
    assert_eq!(typed_over(7, 7), "----theX map----");
    assert_eq!(typed_over(4, 4), "-----the map----");
    assert_eq!(typed_over(11, 11), "----the map-----");
    assert_eq!(typed_over(5, 6), "----tXe map----");
    assert_eq!(typed_over(4, 11), "---------");
}

#[test]
fn a_change_of_look_keeps_links() {
    let page = linked();
    let bold = page.after(toggled(page.between((0, 4), (0, 7)), Look::BOLD));
    assert_eq!(linked_part(&bold), "----the map----");
    let all = page.whole(0, 0);
    let cleared = bold.after(|document| edit::change_formatting(document, all, &plain()));
    assert_eq!(cleared.document, page.document);
}

#[test]
fn text_typed_inside_a_range_belongs_to_it_but_not_at_its_edges() {
    let (mut page, range) = annotated("one [two] three", AnnotationRole::Range);
    page.change(typed(page.caret(0, 5), "X"));
    assert_eq!(covered(&page, &range), "tXwo");
    page.change(typed(page.caret(0, 4), "("));
    page.change(typed(page.caret(0, 9), ")"));
    assert_eq!(page.texts(), ["one (tXwo) three"]);
    assert_eq!(covered(&page, &range), "tXwo");
    let (page, deletion) = annotated("one[ three]", AnnotationRole::Deletion);
    let page = page.after(typed(page.caret(0, 5), "new"));
    assert_eq!(covered(&page, &deletion), " three");
}

#[test]
fn annotations_follow_the_text_and_survive_a_change_of_look() {
    let (mut page, range) = annotated("one [two three]", AnnotationRole::Range);
    page.change(split(page.caret(0, 10)));
    assert_eq!(covered(&page, &range), "two three");
    page.change(backspace(page.caret(1, 0)));
    page.change(toggled(page.between((0, 0), (0, 6)), Look::BOLD));
    let all = page.whole(0, 0);
    page.change(|document| edit::change_formatting(document, all, &plain()));
    assert_eq!(covered(&page, &range), "two three");
    let inside = page.between((0, 4), (0, 7));
    let marks = [
        edit::common_marks(&page.document, inside),
        edit::typing_marks(&page.document, inside),
    ];
    assert_eq!(marks, [Marks::default(), Marks::default()]);
}

#[test]
fn a_joined_paragraph_and_an_unwrapped_box_pass_their_annotations_on() {
    let (_, set) = annotated("[x]", AnnotationRole::Range);
    let noted = |node: Node| Node {
        annotations: set.clone(),
        ..node
    };
    let mut page = page_of(vec![paragraph("one"), noted(paragraph("two"))]);
    page.change(backspace(page.caret(1, 0)));
    assert_eq!(page.block(0).annotations, set);
    let callout = noted(container(NodeKind::Callout));
    let inside = paragraph("boxed").inside(callout.id);
    let mut page = page_of(vec![callout, inside]);
    page.change(backspace(page.caret(0, 0)));
    assert_eq!(page.block(0).annotations, set);
}

#[test]
fn enter_continues_a_list_and_leaves_it_from_an_empty_item() {
    let ticked = ListItem {
        checked: true,
        ..ListItem::new(ListKind::Task, 1)
    };
    let mut page = page_of(vec![item("item", ticked)]);
    page.change(enter(page.caret(0, 4)));
    assert_eq!(page.block(0).list(), Some(ticked));
    assert_eq!(page.block(1).list(), Some(ListItem::new(ListKind::Task, 1)));
    page.change(enter(page.caret(1, 0)));
    assert_eq!(page.block(1).list(), Some(ListItem::new(ListKind::Task, 0)));
    page.change(enter(page.caret(1, 0)));
    assert_eq!(page.block(1).list(), None);
    assert_eq!(page.texts(), ["item", ""]);

    let numbered = ListItem {
        start: Some(5),
        ..ListItem::new(ListKind::Number, 0)
    };
    let page = page_of(vec![item("item", numbered)]);
    let page = page.after(enter(page.caret(0, 2)));
    let lists = [0, 1].map(|index| page.block(index).list());
    let next = ListItem::new(ListKind::Number, 0);
    assert_eq!(lists, [Some(numbered), Some(next)]);
}

#[test]
fn backspace_removes_the_marker_of_an_item_before_joining() {
    let bullet = ListItem::new(ListKind::Bullet, 0);
    let mut page = page_of(vec![item("item", bullet), item("item", bullet)]);
    page.change(backspace(page.caret(1, 0)));
    assert_eq!(page.block(1).list(), None);
    page.change(backspace(page.caret(1, 0)));
    assert_eq!(page.texts(), ["itemitem"]);
    assert_eq!(page.block(0).list(), Some(bullet));
}

#[test]
fn a_quote_is_continued_and_left() {
    let mut page = page_of(vec![paragraph("said").styled(StyleRef::Quote)]);
    let caret = page.change(enter(page.caret(0, 4)));
    assert_eq!(page.block(1).style, StyleRef::Quote);
    page.change(enter(caret));
    assert_eq!(page.texts(), ["said", ""]);
    assert_eq!(page.block(1).style, StyleRef::Body);
}

#[test]
fn a_break_is_removed_before_paragraphs_are_joined() {
    let page = page_of(vec![paragraph("one"), broken(paragraph("two"))]);
    let unbroken = page.after(backspace(page.caret(1, 0)));
    assert_eq!(unbroken.block(1).own_break(), None);
    assert_eq!(unbroken.texts(), ["one", "two"]);
    let forward = page.after(delete(page.caret(0, 3)));
    assert_eq!(forward.document, unbroken.document);
    let joined = unbroken.after(backspace(page.caret(1, 0)));
    assert_eq!(joined.texts(), ["onetwo"]);
}

#[test]
fn a_box_passes_its_break_and_columns_to_its_text() {
    let callout = broken(container(NodeKind::Callout));
    let callout = with_attribute(callout, attribute::COLUMNS, json!(2));
    let id = callout.id;
    let mut page = page_of(vec![
        paragraph("one"),
        callout,
        paragraph("two").inside(id),
        paragraph("three").inside(id),
    ]);
    let unbroken = page.after(backspace(page.caret(1, 0)));
    assert_eq!(unbroken.document.node(id).unwrap().own_break(), None);
    page = page_of(
        page.document
            .roots()
            .iter()
            .skip(1)
            .chain(page.document.siblings(Some(id)))
            .map(|id| Node::clone(page.document.node(*id).unwrap()))
            .collect(),
    );
    page.change(backspace(page.caret(0, 0)));
    assert_eq!(container_count(&page), 0);
    assert_eq!(page.block(0).own_break(), Some(ParagraphBreak::Page));
    assert_eq!(page.block(1).own_break(), None);
    assert_eq!(
        [0, 1].map(|index| page.block(index).columns()),
        [Some(2); 2]
    );
}

#[test]
fn enter_on_an_empty_last_paragraph_leaves_the_box() {
    let mut page = boxed(&["one"], 0, 0);
    let caret = page.change(enter(page.caret(0, 3)));
    assert_eq!(boxes(&page), [true, true]);
    let caret = page.change(enter(caret));
    assert_eq!(boxes(&page), [true, false]);
    assert_eq!(caret, page.caret(1, 0));

    let middle = boxed(&["one", "", "three"], 0, 2);
    let middle = middle.after(enter(middle.caret(1, 0)));
    assert_eq!(boxes(&middle), [true; 4]);

    let only = boxed(&[""], 0, 0);
    let only = only.after(enter(only.caret(0, 0)));
    assert_eq!(boxes(&only), [false]);
}

#[test]
fn backspace_and_delete_work_across_the_edges_of_a_box() {
    let mut page = boxed(&["one", "two", "three"], 1, 1);
    page.change(delete(page.caret(1, 3)));
    assert_eq!(page.texts(), ["one", "twothree"]);
    assert_eq!(boxes(&page), [false, true]);
    page.change(backspace(page.caret(1, 0)));
    assert_eq!(boxes(&page), [false, false]);

    let mut after = boxed(&["one", "two"], 0, 0);
    let caret = after.change(backspace(after.caret(1, 0)));
    assert_eq!(after.texts(), ["onetwo"]);
    assert_eq!(caret, after.caret(0, 3));
}

#[test]
fn deleting_around_a_box_removes_it_and_deleting_inside_keeps_it() {
    let page = boxed(&["one", "two", "three", "four"], 1, 2);
    let inside = page.after(deleted(page.whole(1, 2)));
    assert_eq!(boxes(&inside), [false, true, false]);
    let around = page.after(deleted(page.whole(0, 3)));
    assert_eq!(container_count(&around), 0);

    let line = boxed(&["one", "two"], 1, 1);
    let (emptied, _) = without_blocks(&line, 1, 1);
    assert_eq!(boxes(&emptied), [false, true]);
    assert_eq!(emptied.texts(), ["one", ""]);
    let (gone, _) = without_blocks(&emptied, 1, 1);
    assert_eq!(boxes(&gone), [false]);
}

#[test]
fn backspace_and_delete_remove_an_image_but_no_text() {
    let page = page_of(vec![paragraph("one"), image(), paragraph("two")]);
    assert_eq!(
        page.after(backspace(page.caret(2, 0))).texts(),
        ["one", "two"]
    );
    assert_eq!(page.after(delete(page.caret(0, 3))).texts(), ["one", "two"]);
    for emptied in [
        page.after(backspace(page.caret(1, 0))),
        page.after(delete(page.caret(1, 0))),
    ] {
        assert_eq!(emptied.texts(), ["one", "", "two"]);
        assert_eq!(emptied.block(1).kind, NodeKind::Paragraph);
    }
}

#[test]
fn backspace_removes_the_break_of_an_image_and_delete_keeps_it() {
    let page = page_of(vec![paragraph("one"), broken(image())]);
    let unbroken = page.after(backspace(page.caret(1, 0)));
    assert_eq!(unbroken.block(1).kind, NodeKind::Image);
    assert_eq!(unbroken.block(1).own_break(), None);
    let emptied = page.after(delete(page.caret(1, 0)));
    assert_eq!(emptied.block(1).kind, NodeKind::Paragraph);
    assert_eq!(emptied.block(1).own_break(), Some(ParagraphBreak::Page));
}

#[test]
fn typing_on_an_image_writes_below_it() {
    let page = page_of(vec![image(), paragraph("two")]);
    let page = page.after(typed(page.caret(0, 0), "new"));
    assert_eq!(page.texts(), ["", "new", "two"]);
    assert_eq!(page.block(0).kind, NodeKind::Image);
}

const BEAST: usize = 6;
const PORTRAIT: usize = 7;
const END: usize = 8;

fn unknown_count(page: &Page) -> usize {
    let mut found = 0;
    let mut open: Vec<Id> = page.document.roots().to_vec();
    while let Some(id) = open.pop() {
        let node = page.document.node(id).unwrap();
        found += usize::from(node.is_unknown());
        open.extend(node.children());
    }
    found
}

#[test]
fn typing_beside_an_unknown_block_without_text_leaves_it_alone() {
    let page: Page = everything().into();
    let portrait = page.block(PORTRAIT).clone();
    let page = page.after(typed(page.caret(PORTRAIT, 0), "typed"));
    assert_eq!(page.block(PORTRAIT), &portrait);
    let new = page.block(PORTRAIT + 1);
    assert_eq!(new.kind, NodeKind::Paragraph);
    assert_eq!(new.parent, portrait.parent);
    assert_eq!(new.text().unwrap().as_str(), "typed");
}

#[test]
fn text_is_never_joined_to_an_unknown_block() {
    let unknown = |text: &str| Node {
        kind: NodeKind::from_name("acme.poetry/verse"),
        ..paragraph(text)
    };
    let page = page_of(vec![
        unknown("verse"),
        paragraph("text"),
        unknown(""),
        paragraph(""),
    ]);
    page.assert_unchanged_by(backspace(page.caret(1, 0)));
    page.assert_unchanged_by(delete(page.caret(0, 5)));
    page.assert_unchanged_by(delete(page.caret(1, 4)));
    let shorter = page.after(backspace(page.caret(3, 0)));
    assert_eq!(shorter.texts(), ["verse", "text", ""]);
    assert_eq!(shorter.block(2), page.block(2));
    let divided = page.after(split(page.caret(0, 2)));
    assert!(divided.block(0).is_unknown());
    assert_eq!(divided.block(1).kind, NodeKind::Paragraph);
}

#[test]
fn an_unknown_block_goes_only_when_it_is_selected_whole() {
    let page: Page = everything().into();
    let (cleared, _) = without_blocks(&page, BEAST, BEAST);
    assert_eq!(unknown_count(&cleared), unknown_count(&page));
    assert_eq!(cleared.block(BEAST).text_length(), 0);
    let inside = page.after(deleted(page.between((BEAST, 0), (PORTRAIT, 0))));
    assert_eq!(unknown_count(&inside), unknown_count(&page));
    let around = page.after(deleted(page.whole(BEAST - 1, END)));
    assert_eq!(unknown_count(&around), 0);
}

#[test]
fn a_box_that_fills_a_cell_leaves_an_empty_paragraph() {
    let table = container(NodeKind::Table);
    let row = container(NodeKind::Row).inside(table.id);
    let left = container(NodeKind::Cell).inside(row.id);
    let right = container(NodeKind::Cell).inside(row.id);
    let group = custom("acme/box").inside(left.id);
    let page = page_of(vec![
        paragraph("before"),
        paragraph("a").inside(group.id),
        paragraph("b").inside(right.id),
        table,
        row,
        left,
        right,
        group,
        paragraph("after"),
    ]);
    let emptied = page.after(deleted(page.between((0, 0), (2, 0))));
    assert_eq!(unknown_count(&emptied), 0);
    assert_eq!(emptied.texts(), ["", "", "b", "after"]);
}

#[test]
fn deleting_into_the_notes_keeps_the_notes() {
    let page: Page = everything().into();
    let page = page.after(deleted(page.between((0, 2), (9, 2))));
    assert_eq!(page.texts(), ["ti", "note"]);
    let note = page.document.footnote_holding(page.block(1).id);
    assert!(note.is_some());
}

#[test]
fn text_typed_over_a_selection_takes_its_look() {
    let page = page_of(vec![marked("bold", Marks::of(Look::BOLD))]);
    let page = page.after(typed(page.whole(0, 0), "new"));
    assert_eq!(page.looks(0), [(3, Look::BOLD)]);
}
