use crate::menus::finish;
use crate::shelf::{Shelf, TestFolder};
use gpui::{Modifiers, TestAppContext};
use scribe_app::platform::{MemoryClipboard, use_clipboard};
use scribe_interchange::PasteLook;
use scribe_workspace::Switch;

const WORDS: &str = "<p style='font-size:22pt'>words</p>";

fn open(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    folder.write("One", "");
    let mut shelf = Shelf::in_main_window(folder, cx);
    shelf.open_book(folder);
    shelf.cx.update(|_, cx| {
        use_clipboard(MemoryClipboard::holding(Some(WORDS), Some("words")), cx);
    });
    shelf
}

fn look(shelf: &mut Shelf) -> Option<PasteLook> {
    shelf.view(|view, _, _| view.paste_look())
}

#[gpui::test]
fn the_original_look_is_pasted_from_normal_mode_and_escape_closes_the_bar_first(
    cx: &mut TestAppContext,
) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    shelf.command("editor.vim.toggle");
    shelf.strike("i");
    shelf.strike("ctrl-alt-v");
    assert_eq!(look(&mut shelf), Some(PasteLook::Original));
    assert!(shelf.has("paste-bar"));
    shelf.strike("escape");
    assert!(!shelf.has("paste-bar"));
    assert!(shelf.has("INSERT"));
    shelf.strike("escape");
    assert!(shelf.has("NORMAL"));
    shelf.strike("ctrl-alt-v");
    assert_eq!(look(&mut shelf), Some(PasteLook::Original));
    finish(&mut shelf);
}

#[gpui::test]
fn undoing_from_the_bar_returns_to_the_text(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    shelf.strike("ctrl-v");
    shelf.cx.simulate_modifiers_change(Modifiers::control());
    shelf.cx.simulate_modifiers_change(Modifiers::none());
    shelf.strike("ctrl-z");
    assert!(!shelf.has("paste-bar"));
    shelf.strike("x");
    assert_eq!(shelf.on_page(|page| page.document().plain_text()), "x");
    finish(&mut shelf);
}

#[gpui::test]
fn a_setting_keeps_the_original_look(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    shelf.command("editor.pasteKeepsLook.toggle");
    let is_on = shelf.cx.read(|cx| {
        let settings = shelf.project.read(cx).settings();
        settings.unwrap().is_on(Switch::PasteKeepsLook)
    });
    assert!(is_on);
    shelf.strike("ctrl-v");
    assert_eq!(look(&mut shelf), Some(PasteLook::Original));
    finish(&mut shelf);
}
