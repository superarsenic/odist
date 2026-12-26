use crate::character_styles::with_a_sentence;
use crate::key_file::{KeysOf, keys_of};
use crate::menus::finish;
use crate::shelf::{Shelf, TestFolder};
use crate::vim::in_vim;
use gpui::TestAppContext;
use scribe_commands::KeymapFile;
use scribe_core::style::BoxStyleRef;
use scribe_core::{CharacterStyleRef, Id, StyleRef};

const USED_BY_BOLD: &str = "shortcut-problem-Already used by “Bold”";
const NEEDS_MORE: &str = "shortcut-problem-Use a key together with Ctrl or Alt, or a function key";
const STRONG: &str = "editor.character.apply.strong";

struct OwnStyles {
    paragraph: StyleRef,
    characters: CharacterStyleRef,
    boxed: BoxStyleRef,
    ids: [Id; 3],
}

impl Shelf {
    fn add_own_styles(&mut self) -> OwnStyles {
        let ids = [(); 3].map(|()| Id::generate());
        let own = OwnStyles {
            paragraph: StyleRef::Custom(ids[0]),
            characters: CharacterStyleRef::Custom(ids[1]),
            boxed: BoxStyleRef::Custom(ids[2]),
            ids,
        };
        let (paragraph, characters, boxed) = (own.paragraph, own.characters, own.boxed);
        self.act(|project, _, cx| {
            project.change_styles(
                |styles| {
                    styles
                        .paragraphs
                        .add(paragraph, "Letter", Some(StyleRef::Body));
                    styles.characters.add(characters, "Spell", None);
                    styles.boxes.add(boxed, "Quest", Some(BoxStyleRef::Note));
                },
                cx,
            );
        });
        self.cx.run_until_parked();
        own
    }

    fn style_of_first_block(&mut self) -> StyleRef {
        self.on_page(|page| page.document().first_block().unwrap().style)
    }

    fn run_from_palette(&mut self, name: &str) {
        self.strike("ctrl-shift-p");
        self.cx.simulate_input(name);
        self.strike("enter");
    }
}

#[gpui::test]
fn a_style_gets_its_own_shortcut_in_the_styles_window(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_a_sentence(&folder, cx);
    shelf.show_character_styles();
    shelf.point_and_click("New");
    shelf.strike("ctrl-a");
    shelf.cx.simulate_input("Spell");
    shelf.strike("enter");
    let spell = shelf.own_character_style().unwrap();
    shelf.point_and_click("styles-shortcut-None");
    shelf.strike("ctrl-b");
    assert!(shelf.has(USED_BY_BOLD));
    shelf.strike("x");
    assert!(shelf.has(NEEDS_MORE));
    shelf.strike("ctrl-alt-y");
    shelf.wait_for("the shortcut is kept", |shelf| {
        shelf.has("styles-shortcut-Ctrl+Alt+Y")
    });
    shelf.point_and_click("styles-shortcut-Ctrl+Alt+Y");
    assert!(shelf.has("styles-shortcut-Press the keys…"));
    shelf.strike("escape");
    assert!(shelf.has("styles-dialog"));
    assert!(shelf.has("styles-shortcut-Ctrl+Alt+Y"));
    shelf.strike("escape");
    assert!(!shelf.has("styles-dialog"));

    shelf.select_text(14, 22);
    shelf.strike("ctrl-alt-y");
    let runs = [(14, None), (8, Some(spell)), (10, None)];
    assert_eq!(shelf.styled_runs(), runs);
    shelf.strike("ctrl-alt-y");
    assert_eq!(shelf.styled_runs(), [(32, None)]);

    let CharacterStyleRef::Custom(id) = spell else {
        panic!("an own style");
    };
    let command = format!("editor.character.apply.{id}");
    let written = std::fs::read_to_string(KeysOf(&folder).path()).unwrap();
    assert!(written.contains(&command));
    assert_eq!(keys_of(&mut shelf, &command), "Ctrl+Alt+Y");
    let styles = shelf.cx.read(|cx| shelf.project.read(cx).styles().clone());
    shelf.act(|project, _, cx| {
        project.change_styles(
            |styles| {
                styles.characters.remove(spell);
            },
            cx,
        );
    });
    shelf.cx.run_until_parked();
    assert_eq!(keys_of(&mut shelf, &command), "");
    shelf.act(|project, _, cx| project.change_styles(|now| *now = styles, cx));
    shelf.cx.run_until_parked();
    assert_eq!(keys_of(&mut shelf, &command), "Ctrl+Alt+Y");
    finish(&mut shelf);
}

#[gpui::test]
fn a_shortcut_is_taken_away_and_belongs_to_one_style_at_a_time(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_a_sentence(&folder, cx);
    shelf.show_character_styles();
    shelf.point_and_click("style-row-Strong");
    shelf.point_and_click("styles-shortcut-None");
    shelf.strike("f9");
    shelf.wait_for("the shortcut is kept", |shelf| {
        shelf.has("styles-shortcut-F9")
    });
    shelf.point_and_click("style-row-Emphasis");
    assert!(shelf.has("styles-shortcut-None"));
    shelf.point_and_click("styles-shortcut-None");
    shelf.strike("f9");
    assert!(shelf.has("shortcut-problem-Already used by “Strong”"));
    shelf.point_and_click("style-row-Strong");
    assert!(!shelf.has("shortcut-problem-Already used by “Strong”"));
    shelf.point_and_click("Remove the shortcut");
    shelf.wait_for("the shortcut is gone", |shelf| {
        shelf.has("styles-shortcut-None")
    });
    assert_eq!(keys_of(&mut shelf, STRONG), "");
    shelf.point_and_click("styles-tab-Paragraph");
    assert!(shelf.has("styles-shortcut-Alt+0"));
    finish(&mut shelf);
}

#[gpui::test]
fn a_file_of_keys_with_a_mistake_is_kept_and_the_field_says_why(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_a_sentence(&folder, cx);
    let file = KeysOf(&folder);
    shelf.show_character_styles();
    file.write(&mut shelf, "{ oops");
    shelf.point_and_click("styles-shortcut-None");
    shelf.strike("f9");
    let mistake = KeymapFile::read("{ oops").unwrap_err();
    let told = format!("shortcut-problem-keymap.json can't be changed: {mistake}");
    let told: &'static str = Box::leak(told.into_boxed_str());
    shelf.wait_for("the field says why", |shelf| shelf.has(told));
    assert!(shelf.has("styles-shortcut-None"));
    assert_eq!(std::fs::read_to_string(file.path()).unwrap(), "{ oops");
    shelf.strike("escape");
    shelf.strike("escape");
    finish(&mut shelf);
}

#[gpui::test]
fn own_styles_are_commands_in_the_palette(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_a_sentence(&folder, cx);
    let own = shelf.add_own_styles();
    shelf.run_from_palette("letter");
    assert_eq!(shelf.style_of_first_block(), own.paragraph);
    shelf.select_text(4, 13);
    shelf.run_from_palette("spell");
    let runs = [(4, None), (9, Some(own.characters)), (19, None)];
    assert_eq!(shelf.styled_runs(), runs);
    shelf.run_from_palette("quest");
    let boxed = shelf.view(|view, _, _| view.page().box_style());
    assert_eq!(boxed, Some(own.boxed));
    finish(&mut shelf);
}

#[gpui::test]
fn own_styles_can_be_on_keys_after_the_leader(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_vim(&folder, cx);
    let own = shelf.add_own_styles();
    let id = own.ids[0];
    KeysOf(&folder).write(
        &mut shelf,
        &format!(r#"{{"leaderKeys": {{"sx": "editor.style.apply.{id}"}}}}"#),
    );
    shelf.feed("ione\u{1b} sx");
    assert_eq!(shelf.style_of_first_block(), own.paragraph);
    finish(&mut shelf);
}
