use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::{Bounds, Modifiers, Pixels, ScrollDelta, ScrollEvent, TestAppContext, point, px, size};
use odist_app::editor::Zoom;
use odist_app::files::Project;
use odist_core::{NotePlace, PageNumberPosition, PageSetup, Paper, RunningText};

const SWITCH: &str = "ctrl-alt-shift-l";

impl Shelf {
    fn setup(&mut self) -> PageSetup {
        self.cx.run_until_parked();
        self.cx
            .read(|cx| self.project.read(cx).page_setup().clone())
    }

    fn place_of_view(&mut self) -> (f64, f64, f64) {
        self.cx.run_until_parked();
        self.cx.read(|cx| {
            let chapter = self.project.read(cx).current().unwrap().read(cx);
            let layout = chapter.view().read(cx).page().layout();
            (layout.content_height(), layout.view_height(), layout.top())
        })
    }
}

fn open(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    let shelf = in_a_chapter(folder, cx);
    shelf.cx.simulate_resize(size(px(1200.0), px(900.0)));
    shelf
}

#[gpui::test]
fn the_panel_opens_and_closes_by_shortcut_button_tab_and_escape(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    assert!(!shelf.has("settings"));
    for close in [
        "escape",
        SWITCH,
        "tool-settingsPage",
        "tool-view.pageSetup.toggle",
    ] {
        shelf.strike(SWITCH);
        let panel = shelf.area("settings").unwrap();
        assert_eq!(panel.right(), px(1200.0));
        if close.starts_with("tool-") {
            shelf.point_and_click(close);
        } else {
            shelf.strike(close);
        }
        assert!(!shelf.has("settings"), "{close}");
    }
    shelf.strike("x");
    assert_eq!(shelf.written().trim_end(), "xtext");
    finish(&mut shelf);
}

#[gpui::test]
fn the_panel_covers_the_text_without_laying_it_out_again(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", &"many words ".repeat(400));
    let mut shelf = Shelf::in_main_window(&folder, cx);
    shelf.open_book(&folder);
    let alone = shelf.place_of_view();
    shelf.strike(SWITCH);
    assert_eq!(shelf.place_of_view(), alone);
    shelf.act(|project, _, cx| project.change_page_setup(|setup| setup.pageless = true, cx));
    let pageless = shelf.place_of_view();
    shelf.strike(SWITCH);
    assert_eq!(shelf.place_of_view(), pageless);
    finish(&mut shelf);
}

#[gpui::test]
fn fitting_the_page_uses_the_room_beside_the_panel(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    let fitted = |shelf: &mut Shelf| {
        shelf.point_and_click("view.zoomFitWidth");
        let zoom = shelf.cx.read(|cx| Zoom::of(cx).0);
        shelf.point_and_click("view.zoomFitWidth");
        zoom
    };
    let alone = fitted(&mut shelf);
    shelf.strike(SWITCH);
    assert!(fitted(&mut shelf) < alone * 0.8);
    finish(&mut shelf);
}

#[gpui::test]
fn numbers_change_the_pages_by_keys_buttons_and_typing(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    shelf.strike(SWITCH);
    shelf.point_and_click("field-Columns");
    shelf.strike("up");
    assert_eq!(shelf.setup().columns, 2);
    shelf.point_and_click("Increase: Columns");
    shelf.point_and_click("Increase: Columns");
    assert_eq!(shelf.setup().columns, 3);
    shelf.point_and_click("field-Top margin");
    shelf.strike("ctrl-a");
    shelf.cx.simulate_input("12,55");
    assert_eq!(shelf.setup().margins.top, 25.4);
    shelf.strike("enter");
    assert_eq!(shelf.setup().margins.top, 12.6);
    shelf.strike("ctrl-a");
    shelf.cx.simulate_input("30");
    shelf.point_and_click("field-Left margin");
    assert_eq!(shelf.setup().margins.top, 30.0);
    assert_eq!(shelf.written().trim_end(), "text");
    finish(&mut shelf);
}

#[gpui::test]
fn lists_and_switches_change_the_pages(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    shelf.strike(SWITCH);
    shelf.point_and_click("field-Paper");
    shelf.strike("down enter");
    assert_eq!(shelf.setup().paper, Paper::A5);
    shelf.point_and_click("field-Footnotes");
    shelf.strike("down enter");
    assert_eq!(shelf.setup().note_place, NotePlace::FootOfPage);
    shelf.point_and_click("switch-Show page numbers");
    assert!(!shelf.setup().page_numbers);
    shelf.point_and_click("switch-Number the first page");
    assert!(shelf.setup().number_first_page);
    shelf.point_and_click("field-Layout");
    shelf.strike("down enter");
    assert!(shelf.setup().pageless);
    assert!(!shelf.has("field-Paper"));
    finish(&mut shelf);
}

#[gpui::test]
fn escape_closes_an_open_list_before_the_panel(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    shelf.strike(SWITCH);
    shelf.point_and_click("field-Paper");
    shelf.strike("escape");
    assert!(shelf.has("settings"));
    shelf.strike("escape");
    assert!(!shelf.has("settings"));
    finish(&mut shelf);
}

#[gpui::test]
fn the_setup_is_reset_from_the_menu_of_the_panel(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    shelf.strike(SWITCH);
    shelf.point_and_click("Increase: Columns");
    assert_ne!(shelf.setup(), PageSetup::default());
    shelf.point_and_click("tool-settingsMore");
    shelf.point_and_click("option-view.pageSetup.reset");
    assert_eq!(shelf.setup(), PageSetup::default());
    assert!(shelf.has("settings"));
    finish(&mut shelf);
}

#[gpui::test]
fn clicks_and_scrolling_on_the_panel_never_reach_the_text(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", &"many words ".repeat(4000));
    let mut shelf = Shelf::in_main_window(&folder, cx);
    shelf.open_book(&folder);
    shelf.cx.simulate_resize(size(px(1200.0), px(500.0)));
    shelf.strike(SWITCH);
    let place = |shelf: &mut Shelf| {
        let view = shelf.place_of_view();
        let selection = shelf.cx.read(|cx| {
            let chapter = shelf.project.read(cx).current().unwrap().read(cx);
            chapter.view().read(cx).page().selection()
        });
        (view, selection)
    };
    let before = place(&mut shelf);
    let panel = shelf.area("settings").unwrap();
    for across in [3.0, 150.0, 330.0, 377.0] {
        let position = point(panel.left() + px(across), panel.bottom() - px(6.0));
        shelf
            .cx
            .simulate_mouse_move(position, None, Modifiers::none());
        shelf.cx.simulate_event(ScrollEvent {
            position,
            delta: ScrollDelta::Pixels(point(px(0.0), px(-240.0))),
            ..ScrollEvent::default()
        });
        shelf.cx.simulate_click(position, Modifiers::none());
        assert_eq!(place(&mut shelf), before, "{across}");
    }
    finish(&mut shelf);
}

#[gpui::test]
fn another_chapter_is_covered_too_and_the_panel_starts_closed(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("Two", "second");
    let mut shelf = open(&folder, cx);
    shelf.strike(SWITCH);
    let fit = |shelf: &mut Shelf| {
        shelf.point_and_click("view.zoomFitWidth");
        let zoom = shelf.cx.read(|cx| Zoom::of(cx).0);
        shelf.point_and_click("view.zoomReset");
        zoom
    };
    let first = fit(&mut shelf);
    shelf.open("Two");
    assert!(shelf.has("settings"));
    assert_eq!(fit(&mut shelf), first);
    shelf.act(Project::finish);
    shelf.wait_for("everything is closed", |shelf| shelf.is_finished());
    let mut again = Shelf::in_main_window(&folder, cx);
    again.open_book(&folder);
    assert!(!again.has("settings"));
    finish(&mut again);
}

#[gpui::test]
fn every_row_stays_inside_the_form(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    shelf.strike(SWITCH);
    let form = shelf.area("settings-form").unwrap();
    for name in [
        "field-Paper",
        "field-Top margin",
        "Increase: Top margin",
        "Decrease: Top margin",
        "Increase: Columns",
        "switch-Show page numbers",
    ] {
        let row = shelf.area(name).unwrap();
        assert!(row.left() >= form.left(), "{name}");
        assert!(row.right() <= form.right() - px(14.0), "{name}");
    }
    finish(&mut shelf);
}

#[gpui::test]
fn undoing_in_a_field_leaves_the_text_alone(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    shelf.strike("x");
    shelf.strike(SWITCH);
    shelf.point_and_click("field-Top margin");
    shelf.strike("ctrl-a");
    shelf.cx.simulate_input("40");
    shelf.strike("ctrl-z ctrl-x");
    assert_eq!(shelf.written().trim_end(), "xtext");
    shelf.strike("escape");
    shelf.strike("ctrl-z");
    assert_eq!(shelf.written().trim_end(), "text");
    finish(&mut shelf);
}

#[gpui::test]
fn closing_the_panel_accepts_a_typed_number(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    for (typed, close) in [("31", SWITCH), ("32", "escape")] {
        shelf.strike(SWITCH);
        shelf.point_and_click("field-Top margin");
        shelf.strike("ctrl-a");
        shelf.cx.simulate_input(typed);
        shelf.strike(close);
        assert!(!shelf.has("settings"));
        assert_eq!(shelf.setup().margins.top.to_string(), typed);
    }
    finish(&mut shelf);
}

impl Shelf {
    fn scroll_and_click(&mut self, name: &'static str) {
        let panel = self.area("settings").unwrap();
        for distance in [4_000.0, -120.0] {
            for _ in 0..40 {
                let inside = |place: Bounds<Pixels>| {
                    place.top() >= panel.top() && place.bottom() <= panel.bottom()
                };
                if distance < 0.0 && self.area(name).is_some_and(inside) {
                    return self.point_and_click(name);
                }
                self.cx.simulate_event(ScrollEvent {
                    position: panel.center(),
                    delta: ScrollDelta::Pixels(point(px(0.0), px(distance))),
                    ..ScrollEvent::default()
                });
            }
        }
        panic!("{name} is not in the panel");
    }
}

#[gpui::test]
fn headers_and_footers_are_set_in_the_page_tab(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    shelf.strike(SWITCH);
    shelf.scroll_and_click("header-field-Left");
    shelf.strike("down enter");
    shelf.scroll_and_click("header-field-Right");
    shelf.strike("down down enter");
    shelf.scroll_and_click("footer-field-Left");
    shelf.strike("down down down enter");
    shelf.scroll_and_click("footer-text-Left");
    shelf.cx.simulate_input("Ann Lee");
    shelf.strike("enter");
    let texts = shelf.setup().running_texts;
    assert_eq!(*texts.at(PageNumberPosition::TopLeft), RunningText::Project);
    assert_eq!(
        *texts.at(PageNumberPosition::TopRight),
        RunningText::Chapter
    );
    assert_eq!(
        *texts.at(PageNumberPosition::BottomLeft),
        RunningText::own("Ann Lee")
    );
    assert!(!shelf.has("left-header-field-Left"));
    shelf.scroll_and_click("switch-Different left pages");
    assert_eq!(shelf.setup().left_running_texts, texts.mirrored());
    shelf.scroll_and_click("left-header-field-Left");
    shelf.strike("escape");
    shelf.scroll_and_click("switch-On the first page of a chapter");
    assert!(shelf.setup().running_text_on_first_page);
    finish(&mut shelf);
}
