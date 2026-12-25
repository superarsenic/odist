use crate::desk::Desk;
use gpui::TestAppContext;
use scribe_core::edit::heading_title;
use scribe_core::{Node, StyleRef, StyleSheet, Text};
use std::sync::Arc;

#[gpui::test]
fn enter_splits_a_paragraph_and_backspace_joins_it_again(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["helloworld"], cx);
    desk.put_caret(0, 5);
    desk.press("enter");
    assert_eq!(desk.text(), "hello\nworld");
    assert_eq!(desk.caret(), (1, 0));
    desk.press("backspace");
    assert_eq!(desk.text(), "helloworld");
    assert_eq!(desk.caret(), (0, 5));
    desk.press("enter left delete");
    assert_eq!(desk.text(), "helloworld");
}

#[gpui::test]
fn arrows_and_deletion_work_on_whole_graphemes(cx: &mut TestAppContext) {
    let family = "👩‍👩‍👧‍👦";
    let length = family.chars().count() as u32;
    let mut desk = Desk::new(&[&format!("{family}e\u{301}x")], cx);
    desk.press("right");
    assert_eq!(desk.caret(), (0, length));
    desk.press("right");
    assert_eq!(desk.caret(), (0, length + 2));
    desk.press("backspace");
    assert_eq!(desk.text(), format!("{family}x"));
    desk.press("ctrl-home delete");
    assert_eq!(desk.text(), "x");
}

#[gpui::test]
fn typing_over_a_selection_replaces_it(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["abcdef"], cx);
    desk.press("right shift-right shift-right shift-x");
    desk.press("ctrl-z");
    assert_eq!(desk.text(), "abcdef");
    assert_eq!((desk.anchor(), desk.caret()), ((0, 1), (0, 3)));
    desk.write("X");
    assert_eq!(desk.text(), "aXdef");
}

#[gpui::test]
fn undo_and_redo_restore_text_and_caret(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&[""], cx);
    desk.press("o n e space t w o enter t h r e e");
    desk.press("ctrl-z");
    assert_eq!(desk.text(), "one two\n");
    desk.press("ctrl-z");
    assert_eq!(desk.text(), "one two");
    desk.press("ctrl-z");
    assert_eq!((desk.text().as_str(), desk.caret()), ("one ", (0, 4)));
    desk.press("ctrl-shift-z");
    assert_eq!((desk.text().as_str(), desk.caret()), ("one two", (0, 7)));
}

#[gpui::test]
fn moving_the_caret_away_and_back_ends_what_one_undo_takes_back(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&[""], cx);
    desk.press("a b left right c");
    assert_eq!(desk.text(), "abc");
    desk.press("ctrl-z");
    assert_eq!(desk.text(), "ab");
}

#[gpui::test]
fn a_line_break_stays_inside_the_paragraph(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["ab"], cx);
    desk.press("right shift-enter");
    assert_eq!(desk.page(|page| page.document().block_count()), 1);
    assert_eq!(desk.caret(), (0, 2));
    desk.press("home");
    assert_eq!(desk.caret(), (0, 2));
    desk.press("up");
    assert_eq!(desk.caret(), (0, 0));
}

#[gpui::test]
fn words_are_deleted_in_the_order_of_the_text(cx: &mut TestAppContext) {
    for text in ["one two three", "אחת שתיים שלוש"] {
        let words: Vec<&str> = text.split(' ').collect();
        let mut desk = Desk::new(&[text], cx);
        desk.press("ctrl-end ctrl-backspace");
        assert_eq!(desk.text().trim_end(), [words[0], words[1]].join(" "));
        desk.press("ctrl-home ctrl-delete");
        assert_eq!(desk.text().trim(), words[1]);
        desk.press("ctrl-z ctrl-z");
        assert_eq!(desk.text(), text);
    }
}

#[gpui::test]
fn a_heading_is_followed_by_body_text_and_other_styles_by_themselves(cx: &mut TestAppContext) {
    let mut styles = StyleSheet::default();
    let (part, verse) = (scribe_core::Id::generate(), scribe_core::Id::generate());
    styles.change(|styles| {
        let paragraphs = &mut styles.paragraphs;
        let heading = Some(StyleRef::Heading(1));
        assert!(paragraphs.add(StyleRef::Custom(part), "Part", heading));
        assert!(paragraphs.add(StyleRef::Custom(verse), "Verse", Some(StyleRef::Body)));
    });
    let node = Node::paragraph(Text::plain("Part one")).styled(StyleRef::Custom(part));
    let mut desk = Desk::of_nodes(vec![node], cx);
    let resolved = Arc::clone(styles.resolved());
    desk.change(|page| page.set_styles(resolved));
    desk.press("end enter");
    assert_eq!(desk.styles(), [StyleRef::Custom(part), StyleRef::Body]);
    let node = Node::paragraph(Text::plain("v")).styled(StyleRef::Custom(verse));
    let mut desk = Desk::of_nodes(vec![node], cx);
    let resolved = Arc::clone(styles.resolved());
    desk.change(|page| page.set_styles(resolved));
    desk.press("end enter");
    assert_eq!(desk.styles(), [StyleRef::Custom(verse); 2]);
}

fn outline(desk: &mut Desk) -> Vec<(u8, String)> {
    desk.page(|page| {
        let titled = |section: &scribe_core::edit::Section| {
            let heading = page.document().node(section.heading).unwrap();
            (section.level, heading_title(heading))
        };
        page.outline().sections().iter().map(titled).collect()
    })
}

#[gpui::test]
fn the_outline_follows_edits_undo_and_styles(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["Salt", "The river ran."], cx);
    assert_eq!(outline(&mut desk), []);
    desk.press("alt-2");
    assert_eq!(outline(&mut desk), [(2, "Salt".to_owned())]);
    desk.press("ctrl-z");
    assert_eq!(outline(&mut desk), []);
    desk.press("ctrl-y");
    assert_eq!(outline(&mut desk), [(2, "Salt".to_owned())]);
    let mut styles = StyleSheet::default();
    let scene = StyleRef::Custom(scribe_core::Id::generate());
    let base = Some(StyleRef::Heading(3));
    styles.change(|styles| assert!(styles.paragraphs.add(scene, "Scene", base)));
    let node = Node::paragraph(Text::plain("Ice")).styled(scene);
    let mut desk = Desk::of_nodes(vec![node], cx);
    assert_eq!(outline(&mut desk), []);
    let resolved = Arc::clone(styles.resolved());
    desk.change(|page| page.set_styles(resolved));
    assert_eq!(outline(&mut desk), [(3, "Ice".to_owned())]);
}
