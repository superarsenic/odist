use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::TestAppContext;
use odist_app::editor::{Aids, KnownTags, Zoom};
use std::time::Duration;

const BETWEEN_COUNTS: Duration = Duration::from_millis(250);

fn wait_for_tag(shelf: &mut Shelf, wanted: &str) {
    shelf.wait_for("its tags are known", |shelf| {
        shelf.cx.executor().advance_clock(BETWEEN_COUNTS);
        let KnownTags(known) = shelf.worn();
        known.iter().map(|tag| &*tag.name).eq([wanted])
    });
}

#[gpui::test]
fn each_window_keeps_the_language_the_tags_and_the_zoom_of_its_project(cx: &mut TestAppContext) {
    let folders = [TestFolder::new(), TestFolder::new()];
    let mut british = in_a_chapter(&folders[0], cx);
    let mut american = in_a_chapter(&folders[1], cx);
    british.command("app.extensions.tags");
    american.command("app.extensions.tags");
    british.choose_language_named("English (United Kingdom)");
    american.choose_language_named("English (United States)");
    for shelf in [&mut british, &mut american] {
        shelf.strike("ctrl-a");
    }
    british.insert("colour color #Thames ");
    american.insert("colour color #Hudson ");
    assert_eq!(british.unknown_words(), ["color"]);
    assert_eq!(american.unknown_words(), ["colour"]);
    wait_for_tag(&mut british, "Thames");
    wait_for_tag(&mut american, "Hudson");
    wait_for_tag(&mut british, "Thames");

    british.strike("ctrl-=");
    assert_eq!(british.worn::<Zoom>(), Zoom(1.1));
    assert_eq!(american.worn::<Zoom>(), Zoom(1.0));
    british.command("view.distractionFree.toggle");
    assert!(!british.worn::<Aids>().shows_numbers);
    let numbers = american.worn::<Aids>().shows_numbers;
    american.command("view.lineNumbers.toggle");
    assert_ne!(american.worn::<Aids>().shows_numbers, numbers);
    assert!(!british.worn::<Aids>().shows_numbers);
    british.command("view.distractionFree.toggle");
    assert_eq!(british.unknown_words(), ["color"]);
    finish(&mut british);
    assert_eq!(american.unknown_words(), ["colour"]);
    finish(&mut american);
}
