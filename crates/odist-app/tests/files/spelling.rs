use crate::menus::{finish, in_a_chapter};
use crate::project_search::write_chapter;
use crate::shelf::{Shelf, TestFolder};
use gpui::{Modifiers, MouseButton, TestAppContext, px, size};
use odist_commands::Condition;
use odist_core::{Position, Selection};
use odist_workspace::Format;
use std::time::Duration;

const PAUSE: Duration = Duration::from_millis(500);

impl Shelf {
    pub fn unknown_words(&mut self) -> Vec<String> {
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

    pub fn choose_language_named(&mut self, name: &str) {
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
    shelf.strike("backspace backspace");
    assert_eq!(shelf.unknown_words(), ["wierd"]);
    shelf.strike("left");
    assert_eq!(shelf.unknown_words(), ["wierd", "thi"]);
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

fn with_text(folder: &TestFolder, text: &str, cx: &mut TestAppContext) -> Shelf {
    let mut shelf = in_a_chapter(folder, cx);
    shelf.choose_language_named("English (United States)");
    shelf.strike("ctrl-a");
    shelf.insert(text);
    shelf.strike("ctrl-home");
    shelf.unknown_words();
    shelf
}

impl Shelf {
    fn right_click_on_word_at(&mut self, offset: u32) {
        let place = self.view(|view, _, _| {
            let block = view.page().document().block_at(0).unwrap().id;
            let at = |offset| Position::new(block, offset);
            let word = Selection {
                anchor: at(offset),
                caret: at(offset + 1),
            };
            view.in_window(view.page().layout().selection_rectangles(word)[0])
                .center()
        });
        self.cx
            .simulate_mouse_down(place, MouseButton::Right, Modifiers::none());
        self.cx
            .simulate_mouse_up(place, MouseButton::Right, Modifiers::none());
        self.cx.run_until_parked();
    }
}

#[gpui::test]
fn a_correction_from_the_menu_is_one_undo_step(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_text(&folder, "I recieve a letter", cx);
    shelf.right_click_on_word_at(4);
    assert!(shelf.has("option-editor.spelling.addToProject"));
    shelf.point_and_click("correction-receive");
    assert_eq!(shelf.written(), "I receive a letter");
    assert_eq!(shelf.unknown_words(), [""; 0]);
    shelf.strike("ctrl-z");
    assert_eq!(shelf.written(), "I recieve a letter");
    assert_eq!(shelf.unknown_words(), ["recieve"]);
    shelf.right_click_on_word_at(13);
    assert!(!shelf.has("option-editor.spelling.addToProject"));
    assert!(shelf.has("option-editor.copy"));
    shelf.strike("escape");
    finish(&mut shelf);
}

#[gpui::test]
fn the_shortcut_goes_from_one_unknown_word_to_the_next(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_text(&folder, "teh letter\nis wierd", cx);
    shelf.strike("f7");
    shelf.strike("enter");
    assert_eq!(shelf.written(), "the letter\nis wierd");
    shelf.unknown_words();
    shelf.strike("f7 escape f7");
    shelf.cx.simulate_input("weird");
    shelf.strike("enter");
    assert_eq!(shelf.written(), "the letter\nis weird");
    assert_eq!(shelf.unknown_words(), [""; 0]);
    shelf.strike("f7");
    assert!(shelf.has("message-No unknown words were found in this chapter."));
    finish(&mut shelf);
}

#[gpui::test]
fn a_correction_is_a_tracked_change_while_changes_are_tracked(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_text(&folder, "I recieve it", cx);
    shelf.command("app.extensions.review");
    shelf.command("editor.change.track");
    shelf.strike("f7 enter");
    assert_eq!(shelf.unknown_words(), [""; 0]);
    assert!(shelf.on_page(|page| page.meets(Condition::HasChanges)));
    shelf.command("editor.change.rejectAll");
    assert_eq!(shelf.written(), "I recieve it");
    assert_eq!(shelf.unknown_words(), ["recieve"]);
    finish(&mut shelf);
}

#[gpui::test]
fn added_words_are_known_stay_known_and_can_be_removed(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_text(&folder, "Strahd's blorple", cx);
    assert_eq!(shelf.unknown_words(), ["Strahd's", "blorple"]);
    shelf.command("editor.spelling.addToProject");
    assert_eq!(shelf.unknown_words(), ["blorple"]);
    shelf.strike("f7");
    shelf.cx.simulate_input("your dictionary");
    shelf.strike("enter");
    assert_eq!(shelf.unknown_words(), [""; 0]);
    finish(&mut shelf);
    let mut again = Shelf::in_main_window(&folder, cx);
    again.open_book(&folder);
    assert_eq!(again.unknown_words(), [""; 0]);
    for (word, unknown) in [
        ("Strahd", vec!["Strahd's"]),
        ("blorple", vec!["Strahd's", "blorple"]),
    ] {
        again.command("editor.spelling.words");
        again.cx.simulate_input(word);
        again.strike("enter");
        assert_eq!(again.unknown_words(), unknown);
    }
    finish(&mut again);
}

#[gpui::test]
fn unknown_words_of_all_chapters_are_listed_found_and_added(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    write_chapter(&folder, "Arrival", &["Strahd's blorple lay still."]);
    write_chapter(&folder, "Departure", &["Strahd left."]);
    let mut shelf = Shelf::in_main_window(&folder, cx);
    shelf.open_book(&folder);
    shelf.open("Arrival");
    shelf.choose_language_named("English (United States)");
    assert_eq!(shelf.unknown_words(), ["Strahd's", "blorple"]);
    let open_list = |shelf: &mut Shelf| {
        shelf.command("editor.spelling.list");
        shelf.wait_for("the words are listed", |shelf| shelf.has("palette"));
    };
    open_list(&mut shelf);
    shelf.strike("enter");
    shelf.strike("enter");
    shelf.wait_for("both places are found", |shelf| {
        shelf.has("found-2 in 2 chapters")
    });
    shelf.strike("escape");
    open_list(&mut shelf);
    shelf.strike("enter");
    shelf.cx.simulate_input("project");
    shelf.strike("enter");
    shelf.wait_for("the list is back", |shelf| shelf.has("palette"));
    assert_eq!(shelf.unknown_words(), ["blorple"]);
    shelf.strike("enter");
    shelf.cx.simulate_input("your");
    shelf.strike("enter");
    assert_eq!(shelf.unknown_words(), [""; 0]);
    assert!(!shelf.has("palette"));
    finish(&mut shelf);
}

#[gpui::test]
fn a_chapter_and_a_paragraph_have_languages_of_their_own(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_text(&folder, "Das Haus ist wierd\nMae govannen", cx);
    shelf.cx.simulate_resize(size(px(1200.0), px(800.0)));
    let choose = |shelf: &mut Shelf, command: &str, name: &str| {
        shelf.command(command);
        shelf.cx.simulate_input(name);
        shelf.strike("enter");
    };
    choose(&mut shelf, "editor.language.chapter", "German (Germany)");
    assert!(shelf.has("language-German (Germany)"));
    assert_eq!(shelf.unknown_words(), ["wierd", "Mae", "govannen"]);
    shelf.strike("ctrl-end");
    choose(&mut shelf, "editor.language.text", "not checked");
    assert_eq!(shelf.unknown_words(), ["wierd"]);
    shelf.strike("ctrl-z");
    assert_eq!(shelf.unknown_words(), ["wierd", "Mae", "govannen"]);
    choose(&mut shelf, "editor.language.chapter", "Same as the project");
    assert!(!shelf.has("language-German (Germany)"));
    assert!(shelf.unknown_words().contains(&"Haus".to_owned()));
    finish(&mut shelf);
}

#[gpui::test]
fn a_word_file_brings_the_language_of_a_chapter_back(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let texts = [
        "Der Hafen war still.",
        "This paragraph is longer than the one above it, and it is in English.",
    ];
    write_chapter(&folder, "Ankunft", &texts);
    let mut shelf = Shelf::in_main_window(&folder, cx);
    shelf.open_book(&folder);
    shelf.open("Ankunft");
    shelf.command("editor.language.chapter");
    shelf.cx.simulate_input("german");
    shelf.strike("enter");
    shelf.strike("ctrl-end");
    shelf.command("editor.language.text");
    shelf.cx.simulate_input("english (united states)");
    shelf.strike("enter");
    for (format, name) in [
        (Format::Word, "Still.docx"),
        (Format::OpenDocument, "Leise.odt"),
    ] {
        let file = folder.book().join(name);
        let target = shelf.plan_all(format).target(&file, &[]).unwrap();
        assert_eq!(shelf.write_out(target), Ok(()));
        shelf.wait_for("the file is written", |shelf| !shelf.is_exporting());
        assert!(!shelf.has_problem() && file.is_file());
    }
    let file = folder.book().join("Still.docx");
    shelf.import(&[&file]);
    shelf.wait_for_title(Some("Still"));
    let language = shelf.view(|view, _, _| {
        let document = view.page().document();
        let block = document.block_at(0).unwrap();
        block.text().unwrap().runs()[0].marks.language.clone()
    });
    assert_eq!(language.as_deref(), Some("de"));
    finish(&mut shelf);
}
