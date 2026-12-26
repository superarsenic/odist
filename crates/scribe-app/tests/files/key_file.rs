use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::TestAppContext;
use scribe_app::keys::Keys;
use std::path::PathBuf;
use std::time::Duration;

const BOLD: &str = "editor.format.bold";
const ITALIC: &str = "editor.format.italic";

pub struct KeysOf<'a>(pub &'a TestFolder);

impl KeysOf<'_> {
    pub fn path(&self) -> PathBuf {
        self.0.0.join("data").join("keymap.json")
    }

    pub fn write(&self, shelf: &mut Shelf, text: &str) {
        std::fs::write(self.path(), text).unwrap();
        shelf.cx.executor().advance_clock(Duration::from_secs(1));
        shelf.cx.run_until_parked();
    }
}

pub fn keys_of(shelf: &mut Shelf, command: &str) -> String {
    shelf
        .cx
        .read(|cx| cx.global::<Keys>().keymap.keys_of(command, false))
}

#[gpui::test]
fn the_file_of_keys_is_made_and_read_again_when_it_changes(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    let file = KeysOf(&folder);
    shelf.strike("ctrl-alt-shift-v");
    shelf.strike("space");
    shelf.strike("shift-k");
    shelf.wait_for("the file is made", |_| file.path().exists());
    file.write(
        &mut shelf,
        r#"{"leader": ",", "shortcuts": {"editor.format.italic": "Ctrl+B"},
            "leaderKeys": {"x": "view.lineNumbers.toggle"}}"#,
    );
    assert_eq!(keys_of(&mut shelf, ITALIC), "Ctrl+B");
    assert_eq!(keys_of(&mut shelf, BOLD), "");
    let numbers = |shelf: &mut Shelf| {
        shelf
            .cx
            .read(|cx| scribe_app::editor::Aids::of(cx).shows_numbers)
    };
    assert!(numbers(&mut shelf));
    shelf.strike(", x");
    assert!(!numbers(&mut shelf));
    std::fs::remove_file(file.path()).unwrap();
    shelf.cx.executor().advance_clock(Duration::from_secs(1));
    assert_eq!(keys_of(&mut shelf, BOLD), "Ctrl+B");
    finish(&mut shelf);
}

#[gpui::test]
fn mistakes_in_the_file_are_told_with_their_line(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    std::fs::create_dir_all(folder.0.join("data")).unwrap();
    let file = KeysOf(&folder);
    std::fs::write(
        file.path(),
        r#"{"shortcuts": {"editor.format.bold": "F9"}}"#,
    )
    .unwrap();
    let mut shelf = in_a_chapter(&folder, cx);
    assert_eq!(keys_of(&mut shelf, BOLD), "F9");
    file.write(&mut shelf, "{\n \"shortcuts\": {\n oops");
    assert!(shelf.has("problem-text"));
    assert_eq!(keys_of(&mut shelf, BOLD), "F9");
    shelf.strike("escape");
    assert!(!shelf.has("problem-text"));
    file.write(
        &mut shelf,
        r#"{"shortcuts": {"editor.format.bold": "Ctrl+Nonsense", "editor.format.italic": "F8"}}"#,
    );
    assert!(shelf.has("problem-text"));
    assert_eq!(keys_of(&mut shelf, BOLD), "Ctrl+B");
    assert_eq!(keys_of(&mut shelf, ITALIC), "F8");
    shelf.strike("escape");
    finish(&mut shelf);
}
