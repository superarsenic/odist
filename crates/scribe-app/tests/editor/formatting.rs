use crate::desk::Desk;
use gpui::TestAppContext;
use scribe_app::editor::{EditorCommand, Page};
use scribe_commands::Condition;
use scribe_core::{
    Alignment, ColorChoice, Look, Marks, NamedColor, Node, StyleRef, Text, attribute,
};
use serde_json::json;

const PLAIN: Look = Look::BOLD.without(Look::BOLD);

#[gpui::test]
fn alt_and_a_digit_apply_headings_and_body_text(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["Title"], cx);
    desk.press("ctrl-1");
    assert_eq!(desk.styles(), [StyleRef::Body]);
    for level in 1..=6 {
        desk.press(&format!("alt-{level}"));
        assert_eq!(desk.styles(), [StyleRef::Heading(level)]);
    }
    desk.press("alt-0");
    assert_eq!(desk.styles(), [StyleRef::Body]);
    assert_eq!(desk.text(), "Title");
    desk.press("ctrl-z");
    assert_eq!(desk.styles(), [StyleRef::Heading(6)]);
}

#[gpui::test]
fn a_style_covers_every_selected_paragraph(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["one", "two", "three"], cx);
    desk.select((0, 1), (1, 1));
    for (keys, style) in [
        ("alt-t", StyleRef::Title),
        ("alt-shift-t", StyleRef::Subtitle),
        ("alt-q", StyleRef::Quote),
    ] {
        desk.press(keys);
        assert_eq!(desk.styles(), [style, style, StyleRef::Body]);
    }
}

#[gpui::test]
fn every_look_changes_the_selection_and_back(cx: &mut TestAppContext) {
    for (keys, look) in [
        ("ctrl-b", Look::BOLD),
        ("ctrl-i", Look::ITALIC),
        ("ctrl-u", Look::UNDERLINE),
        ("ctrl-shift-a", Look::ALL_CAPS),
        ("ctrl-shift-k", Look::SMALL_CAPS),
        ("ctrl-shift-x", Look::STRIKETHROUGH),
        ("ctrl-.", Look::SUPERSCRIPT),
        ("ctrl-,", Look::SUBSCRIPT),
    ] {
        let mut desk = Desk::new(&["abcd"], cx);
        desk.select((0, 1), (0, 3));
        desk.press(keys);
        assert_eq!(desk.looks(0), [(1, PLAIN), (2, look), (1, PLAIN)]);
        assert_eq!((desk.anchor(), desk.caret()), ((0, 1), (0, 3)));
        assert_eq!(desk.page(Page::look), look);
        desk.press(keys);
        assert_eq!(desk.looks(0), [(4, PLAIN)]);
        desk.press("ctrl-z");
        assert_eq!(desk.looks(0), [(1, PLAIN), (2, look), (1, PLAIN)]);
    }
}

#[gpui::test]
fn a_look_chosen_without_a_selection_is_for_what_is_typed_next(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["ab"], cx);
    desk.press("end ctrl-b ctrl-i");
    let both = Look::BOLD.with(Look::ITALIC);
    assert_eq!(desk.page(Page::look), both);
    assert!(!desk.page(|page| page.meets(Condition::CanUndo)));
    desk.press("c d ctrl-b ctrl-i e");
    assert_eq!(desk.looks(0), [(2, PLAIN), (2, both), (1, PLAIN)]);
}

#[gpui::test]
fn a_chosen_look_ends_when_the_caret_moves(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["ab"], cx);
    desk.press("end ctrl-b left right c");
    assert_eq!(desk.looks(0), [(3, PLAIN)]);
    desk.press("ctrl-b ctrl-z d");
    assert!(desk.looks(0).iter().all(|(_, look)| *look == PLAIN));
}

#[gpui::test]
fn composed_text_takes_the_chosen_look(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["ab"], cx);
    desk.press("end ctrl-b");
    desk.compose("か", 1);
    desk.write("か");
    assert_eq!(desk.looks(0), [(2, PLAIN), (1, Look::BOLD)]);
}

#[gpui::test]
fn text_composed_over_a_selection_keeps_its_look(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["abcd"], cx);
    desk.select((0, 1), (0, 3));
    desk.press("ctrl-b");
    desk.compose("´", 1);
    desk.write("é");
    assert_eq!(desk.text(), "aéd");
    assert_eq!(desk.looks(0), [(1, PLAIN), (1, Look::BOLD), (1, PLAIN)]);
}

fn sizes(desk: &mut Desk, paragraph: usize) -> Vec<(u32, Option<u16>)> {
    let marks = desk.marks(paragraph).into_iter();
    marks
        .map(|(length, marks)| (length, marks.size_tenths))
        .collect()
}

#[gpui::test]
fn superscript_takes_the_place_of_subscript(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["ab"], cx);
    desk.press("ctrl-a ctrl-, ctrl-.");
    assert_eq!(desk.looks(0), [(2, Look::SUPERSCRIPT)]);
}

#[gpui::test]
fn text_grows_and_shrinks_by_a_point_from_the_size_of_its_style(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["body", "Title"], cx);
    desk.put_caret(1, 0);
    desk.press("alt-1");
    let of_heading = desk.page(|page| page.styles().paragraph(StyleRef::Heading(1)).font_size);
    desk.press("ctrl-a");
    desk.run("editor.format.larger");
    assert_eq!(sizes(&mut desk, 0), [(4, Some(130))]);
    let larger = Some(((of_heading + 1.0) * 10.0) as u16);
    assert_eq!(sizes(&mut desk, 1), [(5, larger)]);
    desk.run("editor.format.smaller");
    assert_eq!(sizes(&mut desk, 0), [(4, None)]);
    assert_eq!(sizes(&mut desk, 1), [(5, None)]);
}

#[gpui::test]
fn the_size_of_text_has_a_smallest_and_a_largest_value(cx: &mut TestAppContext) {
    for (command, size, limit) in [
        ("editor.format.smaller", 45, 40),
        ("editor.format.larger", 3995, 4000),
    ] {
        let marks = Marks {
            size_tenths: Some(size),
            ..Marks::default()
        };
        let node = Node::paragraph(Text::marked("a", marks));
        let mut desk = Desk::of_nodes(vec![node], cx);
        desk.press("ctrl-a");
        for _ in 0..2 {
            desk.run(command);
            assert_eq!(sizes(&mut desk, 0), [(1, Some(limit))]);
        }
    }
}

#[gpui::test]
fn text_takes_colours_and_a_highlight_goes_away_when_chosen_again(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["abcd"], cx);
    desk.select((0, 1), (0, 3));
    let yellow = Some(ColorChoice::Named(NamedColor::Yellow));
    let red = Some(ColorChoice::Named(NamedColor::Red));
    let marks = |desk: &mut Desk| {
        let marks = desk.marks(0).swap_remove(1).1;
        (marks.color, marks.highlight)
    };
    desk.run("editor.format.color.red");
    desk.press("ctrl-shift-h");
    assert_eq!(marks(&mut desk), (red, yellow));
    desk.run("editor.format.highlight.red");
    assert_eq!(marks(&mut desk), (red, red));
    desk.run("editor.format.highlight.red");
    assert_eq!(marks(&mut desk), (red, None));
    desk.run("editor.format.color.red");
    assert_eq!(marks(&mut desk), (red, None));
    desk.run("editor.format.color.none");
    assert_eq!(desk.marks(0), [(4, Marks::default())]);
}

#[gpui::test]
fn a_highlight_on_a_part_of_the_selection_spreads_to_all_of_it(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["abcd"], cx);
    desk.select((0, 0), (0, 2));
    desk.press("ctrl-shift-h ctrl-a ctrl-shift-h");
    let yellow = Marks {
        highlight: Some(ColorChoice::Named(NamedColor::Yellow)),
        ..Marks::default()
    };
    assert_eq!(desk.marks(0), [(4, yellow)]);
}

#[gpui::test]
fn clearing_the_formatting_of_what_is_typed_next_stays_inside_the_link(cx: &mut TestAppContext) {
    let linked = Marks {
        link: Some("https://example.org/a".into()),
        ..Marks::default()
    };
    let node = Node::paragraph(Text::marked("the map", linked.clone()));
    let mut desk = Desk::of_nodes(vec![node], cx);
    desk.put_caret(0, 3);
    desk.press("ctrl-b");
    desk.run("editor.format.larger");
    desk.press("ctrl-\\ x");
    assert_eq!(desk.text(), "thex map");
    assert_eq!(desk.marks(0), [(8, linked)]);
}

#[gpui::test]
fn clearing_the_formatting_of_a_selection_keeps_its_style(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["abcd"], cx);
    desk.press("alt-1 ctrl-a ctrl-b ctrl-shift-h ctrl-\\");
    assert_eq!(desk.marks(0), [(4, Marks::default())]);
    assert_eq!(desk.styles(), [StyleRef::Heading(1)]);
}

#[gpui::test]
fn paragraphs_are_aligned_by_their_shortcuts(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["one", "two", "three"], cx);
    desk.select((0, 1), (1, 1));
    for (keys, alignment) in [
        ("ctrl-shift-e", Alignment::Center),
        ("ctrl-shift-r", Alignment::End),
        ("ctrl-shift-j", Alignment::Justify),
        ("ctrl-shift-l", Alignment::Start),
    ] {
        desk.press(keys);
        let own = [0, 1, 2].map(|paragraph| desk.node(paragraph).alignment());
        assert_eq!(own, [alignment, alignment, Alignment::Start]);
    }
}

#[gpui::test]
fn paragraphs_are_indented_in_steps_and_cleared(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["one"], cx);
    let indent = |desk: &mut Desk| {
        let node = desk.node(0);
        node.attributes.get(attribute::INDENT_START).cloned()
    };
    desk.press("ctrl-m ctrl-m");
    assert_eq!(indent(&mut desk), Some(json!(72)));
    desk.press("ctrl-alt-m");
    assert_eq!(indent(&mut desk), Some(json!(36)));
    desk.run("editor.paragraph.clear");
    assert_eq!(indent(&mut desk), None);
    desk.press("ctrl-z");
    assert_eq!(indent(&mut desk), Some(json!(36)));
}

#[gpui::test]
fn paragraphs_choose_their_columns_and_stay_with_the_next_one(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["one", "two"], cx);
    desk.run("editor.columns.2");
    assert_eq!(desk.node(0).columns(), Some(2));
    assert_eq!(desk.node(1).columns(), None);
    desk.run("editor.columns.0");
    assert_eq!(desk.node(0).columns(), None);
    let own = |desk: &mut Desk| {
        let node = desk.node(0);
        node.attributes.get(attribute::KEEP_WITH_NEXT).cloned()
    };
    desk.run("editor.paragraph.keepWithNext");
    assert_eq!(own(&mut desk), Some(json!(true)));
    desk.run("editor.paragraph.keepWithNext");
    assert_eq!(own(&mut desk), None);
}

#[gpui::test]
fn what_is_switched_on_at_the_caret_is_known(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["one", "two"], cx);
    let is_on = |desk: &mut Desk, id: &str| {
        let command = EditorCommand::called(id).unwrap();
        desk.page(|page| page.is_on(command))
    };
    for id in [
        "editor.format.bold",
        "editor.format.color.red",
        "editor.format.highlight.blue",
        "editor.align.center",
        "editor.paragraph.keepWithNext",
        "editor.columns.2",
        "editor.style.apply.quote",
    ] {
        desk.select((0, 0), (0, 3));
        assert!(!is_on(&mut desk, id), "{id}");
        desk.run(id);
        assert!(is_on(&mut desk, id), "{id}");
        desk.put_caret(1, 0);
        assert!(!is_on(&mut desk, id), "{id}");
    }
}
