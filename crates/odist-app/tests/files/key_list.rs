use crate::key_file::{KeysOf, keys_of};
use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::TestAppContext;
use odist_app::keys::Keys;

const BOLD: &str = "editor.format.bold";
const BOLD_ROW: &str = "key-row-editor.format.bold";
const ITALIC_ROW: &str = "key-row-editor.format.italic";
const RESET: &str = "key-reset";
const SEQUENCE: &str = "key-sequence";

fn with_key_list(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    let mut shelf = in_a_chapter(folder, cx);
    shelf.command("app.keyBindings");
    assert!(shelf.has("preferences-title-Key bindings"));
    shelf
}

fn search(shelf: &mut Shelf, text: &str) {
    shelf.point_and_click("key-search");
    shelf.strike("ctrl-a");
    shelf.cx.simulate_input(text);
    shelf.cx.run_until_parked();
}

fn sequences(shelf: &mut Shelf, command: &str) -> Vec<String> {
    shelf.cx.read(|cx| {
        let leader = &cx.global::<Keys>().keymap.leader;
        let sequences = leader.sequences_of(command);
        sequences.into_iter().map(ToOwned::to_owned).collect()
    })
}

#[gpui::test]
fn commands_are_found_by_their_name_and_by_their_keys(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_key_list(&folder, cx);
    search(&mut shelf, "bold");
    assert!(shelf.has(BOLD_ROW) && !shelf.has(ITALIC_ROW));
    search(&mut shelf, "ctrl+i");
    assert!(shelf.has(ITALIC_ROW) && !shelf.has(BOLD_ROW));
    search(&mut shelf, "no such command");
    assert!(!shelf.has(ITALIC_ROW) && !shelf.has("styles-shortcut-None"));
    shelf.strike("escape");
    assert!(!shelf.has("preferences-dialog"));
    finish(&mut shelf);
}

#[gpui::test]
fn a_shortcut_is_changed_removed_and_reset_in_the_list(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_key_list(&folder, cx);
    search(&mut shelf, "bold");
    shelf.point_and_click(BOLD_ROW);
    assert!(!shelf.has(RESET));
    shelf.point_and_click("styles-shortcut-Ctrl+B");
    shelf.strike("ctrl-i");
    assert!(shelf.has("shortcut-problem-Already used by “Italic”"));
    shelf.strike("f8");
    shelf.wait_for("the shortcut is kept", |shelf| {
        shelf.has("styles-shortcut-F8")
    });
    assert_eq!(keys_of(&mut shelf, BOLD), "F8");
    let written = std::fs::read_to_string(KeysOf(&folder).path()).unwrap();
    assert!(written.contains("F8"));
    shelf.point_and_click("Remove the shortcut");
    shelf.wait_for("the shortcut is gone", |shelf| {
        shelf.has("styles-shortcut-None")
    });
    shelf.point_and_click(RESET);
    shelf.wait_for("the shortcut is back", |shelf| {
        shelf.has("styles-shortcut-Ctrl+B")
    });
    assert!(!shelf.has(RESET));
    finish(&mut shelf);
}

#[gpui::test]
fn the_keys_after_the_leader_are_changed_and_never_clash(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_key_list(&folder, cx);
    assert!(!shelf.has(SEQUENCE));
    shelf.strike("escape");
    shelf.strike("ctrl-alt-shift-v");
    shelf.command("app.keyBindings");
    search(&mut shelf, "bold");
    shelf.point_and_click(BOLD_ROW);
    for clashing in ["fi", "f", "fix"] {
        shelf.point_and_click(SEQUENCE);
        shelf.strike("ctrl-a");
        shelf.cx.simulate_input(clashing);
        shelf.strike("enter");
        assert!(shelf.has("error"), "{clashing}");
        assert_eq!(sequences(&mut shelf, BOLD), ["fb"]);
    }
    shelf.point_and_click(SEQUENCE);
    shelf.strike("ctrl-a");
    shelf.cx.simulate_input("Zb");
    shelf.strike("enter");
    shelf.wait_for("the keys are kept", |shelf| {
        sequences(shelf, BOLD) == ["Zb"]
    });
    assert!(!shelf.has("error"));
    shelf.point_and_click(RESET);
    shelf.wait_for("the keys are back", |shelf| {
        sequences(shelf, BOLD) == ["fb"]
    });
    finish(&mut shelf);
}

#[gpui::test]
fn typed_keys_stay_when_other_settings_are_saved_meanwhile(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_key_list(&folder, cx);
    shelf.strike("escape");
    shelf.strike("ctrl-alt-shift-v");
    shelf.command("app.keyBindings");
    search(&mut shelf, "bold");
    shelf.point_and_click(BOLD_ROW);
    let save_others = |shelf: &mut Shelf| {
        shelf.cx.update(|_, cx| {
            cx.global_mut::<Keys>();
        });
        shelf.cx.run_until_parked();
    };
    let type_keys = |shelf: &mut Shelf, keys: &str| {
        shelf.point_and_click(SEQUENCE);
        shelf.strike("ctrl-a");
        shelf.cx.simulate_input(keys);
        save_others(shelf);
        shelf.strike("enter");
    };
    type_keys(&mut shelf, "fi");
    assert!(shelf.has("error"));
    save_others(&mut shelf);
    assert!(shelf.has("error"));
    type_keys(&mut shelf, "Zb");
    shelf.wait_for("the keys are kept", |shelf| {
        sequences(shelf, BOLD) == ["Zb"]
    });
    assert!(!shelf.has("error"));
    finish(&mut shelf);
}

#[gpui::test]
fn the_arrow_keys_go_through_the_list(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_key_list(&folder, cx);
    search(&mut shelf, "ctrl+b");
    let first = keys_of(&mut shelf, BOLD);
    assert_eq!(first, "Ctrl+B");
    search(&mut shelf, "yellow");
    shelf.strike("down");
    shelf.strike("down");
    assert!(shelf.has("styles-shortcut-Ctrl+Shift+H"));
    shelf.strike("up");
    assert!(!shelf.has("styles-shortcut-Ctrl+Shift+H"));
    finish(&mut shelf);
}

#[gpui::test]
fn the_palette_offers_the_page_before_the_file(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.strike("ctrl-shift-p");
    shelf.cx.simulate_input("Key bindings");
    shelf.strike("enter");
    assert!(shelf.has("preferences-title-Key bindings"));
    finish(&mut shelf);
}

#[gpui::test]
fn the_commands_used_last_are_offered_first(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.insert("word");
    shelf.strike("ctrl-a ctrl-shift-p");
    shelf.cx.simulate_input("Italic");
    shelf.strike("enter");
    shelf.cx.run_until_parked();
    let looks = |shelf: &mut Shelf| shelf.on_page(|page| page.look());
    let first = looks(&mut shelf);
    shelf.strike("ctrl-shift-p enter");
    shelf.cx.run_until_parked();
    assert_ne!(looks(&mut shelf), first);
    finish(&mut shelf);
}
