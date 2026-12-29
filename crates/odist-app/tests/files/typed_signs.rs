use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use crate::vim::in_vim;
use gpui::TestAppContext;
use odist_core::{ListKind, Look, NodeKind, StyleRef};
use odist_workspace::Switch;

fn looks(shelf: &mut Shelf, block: usize) -> Vec<(String, Look)> {
    shelf.on_page(|page| {
        let text = page.document().block_at(block).unwrap().text().unwrap();
        let mut letters = text.as_str().chars();
        let runs = text.runs().iter();
        runs.map(|run| {
            let part = letters.by_ref().take(run.length as usize).collect();
            (part, run.marks.look)
        })
        .collect()
    })
}

fn in_an_empty_chapter(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    let mut shelf = in_a_chapter(folder, cx);
    shelf.strike("ctrl-a backspace");
    shelf
}

fn style(shelf: &mut Shelf, block: usize) -> StyleRef {
    shelf.on_page(|page| page.document().block_at(block).unwrap().style)
}

#[gpui::test]
fn typed_signs_become_formatting_and_one_undo_brings_them_back(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_an_empty_chapter(&folder, cx);
    shelf.cx.simulate_input("a **bold** end");
    let plain = Look::default();
    let expected = [("a ", plain), ("bold", Look::BOLD), (" end", plain)];
    let expected = expected.map(|(text, look)| (text.to_owned(), look));
    assert_eq!(looks(&mut shelf, 0), expected);
    shelf.strike("ctrl-a backspace");
    shelf.cx.simulate_input("a *b*");
    assert_eq!(shelf.text(), "a b");
    shelf.strike("ctrl-z");
    assert_eq!(shelf.text(), "a *b*");
    shelf.cx.simulate_input(" c");
    assert_eq!(shelf.text(), "a *b* c");
    shelf.strike("enter");
    shelf.cx.simulate_input("## Storm");
    assert_eq!(style(&mut shelf, 1), StyleRef::Heading(2));
    shelf.strike("enter");
    shelf.cx.simulate_input("[map](example.org)");
    assert!(shelf.text().ends_with("Storm\nmap"));
    finish(&mut shelf);
}

#[gpui::test]
fn signs_stay_text_while_the_shortcuts_are_off(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_an_empty_chapter(&folder, cx);
    assert!(shelf.is_turned_on(Switch::MarkdownShortcuts));
    shelf.command("editor.markdownShortcuts.toggle");
    assert!(!shelf.is_turned_on(Switch::MarkdownShortcuts));
    let typed = "# a **b** *c* `d` ~~e~~ ==f== [g](h.org)";
    shelf.cx.simulate_input(typed);
    assert_eq!(shelf.text(), typed);
    for typed in ["- a", "1. b", "[] c", "> d", "---"] {
        shelf.strike("enter");
        shelf.cx.simulate_input(typed);
        assert!(shelf.text().ends_with(&format!("\n{typed}")));
    }
    shelf.strike("enter");
    let has_lines = |shelf: &mut Shelf| {
        shelf.on_page(|page| {
            let mut blocks = page.document().blocks();
            blocks.any(|block| block.kind == NodeKind::HorizontalLine)
        })
    };
    assert!(!has_lines(&mut shelf));
    shelf.command("editor.markdownShortcuts.toggle");
    shelf.cx.simulate_input("---");
    shelf.strike("enter");
    assert!(has_lines(&mut shelf));
    finish(&mut shelf);
}

#[gpui::test]
fn vim_mode_types_signs_and_repeats_them(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_vim(&folder, cx);
    shelf.feed("o- a **b** c\u{1b}");
    let expected = looks(&mut shelf, 1);
    assert_eq!(expected.len(), 3);
    assert_eq!(expected[1], ("b".to_owned(), Look::BOLD));
    shelf.feed("gg.");
    assert_eq!(looks(&mut shelf, 1), expected);
    assert_eq!(looks(&mut shelf, 2), expected);
    let kind = shelf.on_page(|page| page.document().block_at(1).unwrap().list().unwrap().kind);
    assert_eq!(kind, ListKind::Bullet);
    let is_there = |shelf: &mut Shelf, count| shelf.text().matches("a b c").count() == count;
    let before = shelf.text().matches("a b c").count();
    shelf.feed("gg.");
    assert!(is_there(&mut shelf, before + 1));
    shelf.feed("u");
    assert!(is_there(&mut shelf, before));
    finish(&mut shelf);
}
