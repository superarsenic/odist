use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::TestAppContext;
use std::time::Duration;

const PAUSE: Duration = Duration::from_millis(500);

impl Shelf {
    fn unknown_words(&mut self) -> Vec<String> {
        for _ in 0..2 {
            self.cx.run_until_parked();
            self.cx.executor().advance_clock(PAUSE);
        }
        self.cx.run_until_parked();
        self.view(|view, _, _| {
            let document = view.page().document();
            let blocks = document.blocks().filter_map(|block| {
                let ranges = view.unknown_words_in(block.id).into_iter();
                let text = block.text()?;
                Some(ranges.filter_map(|range| text.slice(range.start, range.end)))
            });
            let words = blocks.flatten();
            words.map(|word| word.as_str().to_owned()).collect()
        })
    }

    fn choose_language_named(&mut self, name: &str) {
        self.command("workspace.language");
        self.cx.simulate_input(name);
        self.strike("enter");
    }
}

#[gpui::test]
fn unknown_words_follow_the_text_and_the_language(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.choose_language_named("English (United States)");
    shelf.strike("ctrl-a");
    shelf.insert("teh colour\nof wierd things");
    assert_eq!(shelf.unknown_words(), ["teh", "colour", "wierd"]);
    shelf.choose_language_named("English (United Kingdom)");
    assert_eq!(shelf.unknown_words(), ["teh", "wierd"]);
    shelf.choose_language_named("Finnish");
    assert_eq!(shelf.unknown_words(), [""; 0]);
    finish(&mut shelf);
}

#[gpui::test]
fn the_word_being_typed_is_left_alone_until_the_cursor_leaves(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.choose_language_named("English (United States)");
    shelf.strike("ctrl-a");
    shelf.insert("the wierd");
    assert_eq!(shelf.unknown_words(), [""; 0]);
    shelf.strike("left");
    assert_eq!(shelf.unknown_words(), ["wierd"]);
    shelf.strike("right");
    assert_eq!(shelf.unknown_words(), ["wierd"]);
    shelf.insert(" thing");
    assert_eq!(shelf.unknown_words(), ["wierd"]);
    finish(&mut shelf);
}

#[gpui::test]
fn the_check_is_turned_off_and_stays_off(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.choose_language_named("English (United States)");
    shelf.strike("ctrl-a");
    shelf.insert("teh end");
    assert_eq!(shelf.unknown_words(), ["teh"]);
    shelf.command("view.spelling.toggle");
    assert_eq!(shelf.unknown_words(), [""; 0]);
    finish(&mut shelf);
    let mut again = Shelf::in_main_window(&folder, cx);
    again.open_book(&folder);
    assert_eq!(again.unknown_words(), [""; 0]);
    again.command("view.spelling.toggle");
    assert_eq!(again.unknown_words(), ["teh"]);
    finish(&mut again);
}
