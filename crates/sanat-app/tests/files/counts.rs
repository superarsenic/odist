use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::{Modifiers, TestAppContext};
use std::time::Duration;

const PATIENCE: Duration = Duration::from_secs(1);

impl Shelf {
    pub fn point_at(&mut self, name: &'static str) {
        self.cx.executor().advance_clock(PATIENCE);
        let place = self.area(name).unwrap().center();
        self.cx.simulate_mouse_move(place, None, Modifiers::none());
        self.cx.executor().advance_clock(PATIENCE);
        self.cx.run_until_parked();
    }
}

#[gpui::test]
fn pointing_at_the_words_shows_characters_and_paragraphs(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.strike("ctrl-a");
    shelf.insert("one well-known word\ntwo");
    shelf.point_at("4 words");
    assert!(shelf.has("Words: 4"));
    assert!(shelf.has("Characters: 22"));
    assert!(shelf.has("Paragraphs: 2"));
    assert!(!shelf.has("Selected text"));
    finish(&mut shelf);
}

#[gpui::test]
fn the_counts_are_those_of_the_selection(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.strike("ctrl-a");
    shelf.insert("one two three\nfour");
    shelf.strike("ctrl-home shift-end");
    shelf.point_at("3 of 4 words");
    assert!(shelf.has("Selected text"));
    assert!(shelf.has("Words: 3"));
    assert!(shelf.has("Characters: 13"));
    assert!(shelf.has("Paragraphs: 1"));
    finish(&mut shelf);
}
