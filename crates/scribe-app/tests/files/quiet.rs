use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use crate::vim::in_vim;
use gpui::{Modifiers, TestAppContext, point, px, size};
use scribe_app::editor::Aids;
use scribe_store::StoreError;
use scribe_workspace::Switch;
use std::time::Duration;

const HINT: &str = "F11 leaves distraction-free mode";

impl Shelf {
    fn is_full_screen(&mut self) -> bool {
        self.cx.run_until_parked();
        self.cx.update(|window, _| window.is_fullscreen())
    }

    fn turn_on(&mut self, switch: Switch) {
        self.cx.read(|cx| {
            let settings = self.project.read(cx).settings().unwrap();
            settings.turn(switch, true);
        });
        self.cx.run_until_parked();
    }

    fn aids(&mut self) -> Aids {
        self.cx.read(Aids::of)
    }

    fn off_centre(&mut self) -> f32 {
        self.cx.run_until_parked();
        let caret = self.view(|view, _, cx| {
            let caret = view.step(cx, |page| {
                let caret = page.selection().caret;
                page.layout_mut().caret_rectangle(caret).unwrap()
            });
            view.in_window(caret)
        });
        let window = self.cx.update(|window, _| window.viewport_size());
        f32::from(caret.center().y - window.height / 2.0).abs()
    }
}

fn with_many_lines(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    let mut shelf = in_a_chapter(folder, cx);
    shelf.cx.simulate_resize(size(px(1300.0), px(850.0)));
    for _ in 0..60 {
        shelf.strike("enter");
        shelf.cx.simulate_input("some words");
    }
    shelf
}

#[gpui::test]
fn only_the_text_is_shown_and_everything_comes_back(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.cx.simulate_resize(size(px(1400.0), px(900.0)));
    shelf.strike("ctrl-shift-f ctrl-alt-shift-l");
    let bars = ["menu-File", "commands", "Saved", "sidebar", "settings"];
    shelf.wait_until_saved();
    for bar in bars {
        assert!(shelf.has(bar), "{bar}");
    }
    let had_numbers = shelf.aids().shows_numbers;
    shelf.strike("f11");
    assert!(shelf.is_full_screen());
    for bar in bars {
        assert!(!shelf.has(bar), "{bar}");
    }
    assert!(!shelf.aids().shows_numbers);
    assert!(shelf.has(HINT));
    shelf.cx.executor().advance_clock(Duration::from_secs(5));
    assert!(!shelf.has("quiet-status"));
    shelf.cx.simulate_input("typed");
    assert!(shelf.written().contains("typed"));
    shelf.strike("ctrl-shift-f");
    assert!(shelf.has("sidebar"));
    shelf.strike("f11");
    assert!(!shelf.is_full_screen());
    shelf.wait_until_saved();
    for bar in bars {
        assert!(shelf.has(bar), "{bar}");
    }
    assert_eq!(shelf.aids().shows_numbers, had_numbers);
    finish(&mut shelf);
}

#[gpui::test]
fn leaving_the_full_screen_in_another_way_ends_the_mode(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.strike("f11");
    assert!(!shelf.has("commands"));
    shelf.cx.update(|window, _| window.toggle_fullscreen());
    assert!(shelf.has("commands"));
    assert!(!shelf.is_full_screen());
    finish(&mut shelf);
}

#[gpui::test]
fn trouble_and_the_command_line_of_vim_are_still_told(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_vim(&folder, cx);
    shelf.strike("f11");
    shelf.feed(":vsp");
    assert!(shelf.has("quiet-status") && shelf.has(":vsp"));
    shelf.strike("escape");
    shelf.break_disk(StoreError::DiskFull);
    shelf.feed("ihello");
    shelf.wait_for("the trouble is told", |shelf| shelf.has("Not saved"));
    shelf.repair_disk();
    shelf.feed("!");
    shelf.strike("escape f11");
    shelf.wait_until_saved();
    finish(&mut shelf);
}

#[gpui::test]
fn the_line_being_written_stays_in_the_middle(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_many_lines(&folder, cx);
    shelf.turn_on(Switch::TypewriterScrolling);
    assert!(shelf.off_centre() > 20.0);
    shelf.strike("f11");
    assert!(shelf.off_centre() < 2.0);
    shelf.strike("enter");
    shelf.cx.simulate_input("more");
    assert!(shelf.off_centre() < 2.0);
    shelf.strike("ctrl-home");
    assert!(shelf.off_centre() < 2.0);

    let window = shelf.cx.update(|window, _| window.viewport_size());
    let place = point(window.width / 2.0, window.height * 0.75);
    shelf.cx.simulate_click(place, Modifiers::none());
    assert!(shelf.selection().is_empty());
    assert!(shelf.off_centre() > 100.0);
    shelf.cx.simulate_input("x");
    assert!(shelf.off_centre() < 2.0);
    shelf.strike("ctrl-home f11");
    assert_eq!(shelf.view(|view, _, _| view.page().layout().top()), 0.0);
    assert!(shelf.caret_height_in(0) >= 0.0);
    finish(&mut shelf);
}

#[gpui::test]
fn the_other_paragraphs_are_dimmed_only_in_the_mode(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.turn_on(Switch::DimOtherParagraphs);
    assert!(!shelf.aids().dims_others);
    shelf.strike("f11");
    assert!(shelf.aids().dims_others);
    shelf.strike("f11");
    assert!(!shelf.aids().dims_others);
    finish(&mut shelf);
}
