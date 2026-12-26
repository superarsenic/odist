use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::{Bounds, Modifiers, Pixels, TestAppContext, point, px};
use gpui_component::Root;
use scribe_app::editor::BoxCommand;
use scribe_app::window::MainWindow;
use scribe_core::edit;
use scribe_core::style::BoxStyleRef;
use scribe_core::{Id, attribute};

const CHOOSE: &str = "ctrl-alt-b";
const SWITCH_VIM: &str = "ctrl-alt-shift-v";
const FIELD: &str = "label-field";

impl Shelf {
    fn callout(&mut self) -> Option<Id> {
        self.view(|view, _, _| {
            let page = view.page();
            Some(edit::callout_around(page.document(), page.selection())?.id)
        })
    }

    fn of_callout(&mut self, name: &str) -> Option<String> {
        self.view(|view, _, _| {
            let page = view.page();
            let callout = edit::callout_around(page.document(), page.selection())?;
            Some(callout.attributes.get(name)?.as_str()?.to_owned())
        })
    }

    fn is_boxed_as(&mut self, style: BoxStyleRef) -> bool {
        self.view(|view, _, _| view.page().is_on_in_box(BoxCommand::Toggle(style)))
    }

    fn offered_titles(&mut self) -> Vec<(String, String)> {
        self.cx.update(|window, cx| {
            let main = window.root::<Root>().flatten().unwrap();
            let main = main
                .read(cx)
                .view()
                .clone()
                .downcast::<MainWindow>()
                .unwrap();
            let palette = main.read(cx).palette().unwrap().read(cx);
            let entries = palette.entries().iter();
            entries
                .map(|entry| (entry.title.clone(), entry.detail.clone()))
                .collect()
        })
    }

    fn label(&mut self) -> Bounds<Pixels> {
        let callout = self.callout().unwrap();
        self.view(|view, _, _| view.label_place(callout).unwrap())
    }

    fn click_label(&mut self) {
        let label = self.label();
        let place = label.origin + point(px(8.0), label.size.height / 2.0);
        self.cx.simulate_click(place, Modifiers::none());
        self.cx.run_until_parked();
    }

    fn ask_in_palette(&mut self, command: &str) {
        self.strike("ctrl-shift-p");
        self.cx.simulate_input(command);
        self.strike("enter");
    }
}

#[gpui::test]
fn a_box_is_chosen_by_its_name_and_taken_apart_in_the_list(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.strike(CHOOSE);
    let titles = shelf.offered_titles();
    let names = ["Note", "Tip", "Warning", "Sidebar", "Read-aloud text"];
    let shown: Vec<_> = titles.iter().map(|(title, _)| title.as_str()).collect();
    assert_eq!(shown[..names.len()], names);
    assert!(!shown.contains(&"Unbox, keep the text"));
    shelf.cx.simulate_input("war");
    shelf.strike("enter");
    assert!(!shelf.has("palette"));
    assert!(shelf.is_boxed_as(BoxStyleRef::Warning));
    shelf.strike("x");
    assert_eq!(shelf.written(), "xtext");
    shelf.strike(CHOOSE);
    let warning = ("Warning".to_owned(), "current".to_owned());
    assert!(shelf.offered_titles().contains(&warning));
    shelf.cx.simulate_input("unbox");
    shelf.strike("enter");
    assert_eq!(shelf.callout(), None);
    finish(&mut shelf);
}

#[gpui::test]
fn escape_and_a_name_that_matches_nothing_change_nothing(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.strike(CHOOSE);
    shelf.cx.simulate_input("zzz");
    assert!(shelf.offered_titles().is_empty());
    shelf.strike("enter");
    assert!(shelf.has("palette"));
    shelf.strike("escape");
    assert!(!shelf.has("palette"));
    assert_eq!(shelf.callout(), None);
    finish(&mut shelf);
}

#[gpui::test]
fn boxes_are_reached_with_leader_keys(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.strike(SWITCH_VIM);
    shelf.feed(" bo");
    assert!(shelf.has("palette"));
    shelf.cx.simulate_input("sid");
    shelf.strike("enter");
    assert!(shelf.is_boxed_as(BoxStyleRef::Sidebar));
    shelf.feed(" bn");
    assert!(shelf.is_boxed_as(BoxStyleRef::Note));
    finish(&mut shelf);
}

#[gpui::test]
fn one_box_gets_its_own_colour_and_goes_back_to_that_of_its_style(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.strike(CHOOSE);
    shelf.strike("enter");
    assert!(shelf.is_boxed_as(BoxStyleRef::Note));
    shelf.ask_in_palette("colour of the box");
    let titles = shelf.offered_titles();
    assert_eq!(titles.len(), 8);
    assert_eq!(titles[0], ("As in the style".into(), "current".into()));
    shelf.cx.simulate_input("purple");
    shelf.strike("enter");
    let color = shelf.of_callout(attribute::CALLOUT_COLOR);
    assert_eq!(color.as_deref(), Some("purple"));
    shelf.ask_in_palette("colour of the box");
    shelf.strike("enter");
    assert_eq!(shelf.of_callout(attribute::CALLOUT_COLOR), None);
    finish(&mut shelf);
}

#[gpui::test]
fn clicking_the_label_of_a_box_renames_it(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.strike(CHOOSE);
    shelf.strike("enter");
    let title = |shelf: &mut Shelf| shelf.of_callout(attribute::CALLOUT_TITLE);
    shelf.click_label();
    assert!(shelf.has(FIELD));
    let (field, label) = (shelf.area(FIELD).unwrap(), shelf.label());
    assert!((field.top() - label.top()).abs() < px(1.0));
    shelf.strike("end");
    shelf.cx.simulate_input(": read this first");
    shelf.strike("enter");
    assert!(!shelf.has(FIELD));
    assert_eq!(title(&mut shelf).as_deref(), Some("Note: read this first"));
    assert_eq!(shelf.written(), "text");
    shelf.click_label();
    shelf.cx.simulate_input("Dropped");
    shelf.strike("escape");
    assert_eq!(title(&mut shelf).as_deref(), Some("Note: read this first"));
    shelf.strike("ctrl-z");
    assert_eq!(title(&mut shelf), None);
    shelf.strike("x");
    assert_eq!(shelf.written(), "xtext");
    finish(&mut shelf);
}

#[gpui::test]
fn a_press_outside_accepts_a_label_and_an_empty_one_is_the_usual(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.strike(CHOOSE);
    shelf.strike("enter");
    shelf.click_label();
    shelf.cx.simulate_input("Beware");
    let below = shelf.area(FIELD).unwrap().bottom_left() + point(px(4.0), px(200.0));
    shelf.cx.simulate_click(below, Modifiers::none());
    shelf.cx.run_until_parked();
    assert!(!shelf.has(FIELD));
    let title = shelf.of_callout(attribute::CALLOUT_TITLE);
    assert_eq!(title.as_deref(), Some("Beware"));
    shelf.click_label();
    shelf.strike("backspace enter");
    assert_eq!(shelf.of_callout(attribute::CALLOUT_TITLE), None);
    finish(&mut shelf);
}

#[gpui::test]
fn a_box_without_a_label_is_given_one_by_command(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.strike(CHOOSE);
    shelf.cx.simulate_input("sidebar");
    shelf.strike("enter");
    let callout = shelf.callout().unwrap();
    let has_label = |shelf: &mut Shelf| {
        shelf.view(|view, _, _| view.page().layout().box_label_area(callout).is_some())
    };
    assert!(!has_label(&mut shelf));
    shelf.ask_in_palette("label of the box");
    assert!(shelf.has(FIELD));
    shelf.cx.simulate_input("Aside");
    shelf.strike("enter");
    assert!(has_label(&mut shelf));
    finish(&mut shelf);
}
