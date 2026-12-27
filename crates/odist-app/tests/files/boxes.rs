use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::{Bounds, Modifiers, Pixels, TestAppContext, point, px, size};
use gpui_component::Root;
use odist_app::editor::{BoxCommand, EditorCommand, NamedPart};
use odist_app::window::MainWindow;
use odist_core::edit;
use odist_core::style::{BoxEdge, BoxLook, BoxStyleRef, BoxStyles};
use odist_core::{ColorChoice, Id, NamedColor, attribute};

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

    pub fn offered_titles(&mut self) -> Vec<(String, String)> {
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
        self.view(|view, _, _| view.place_to_name(NamedPart::Box(callout)).unwrap())
    }

    fn click_label(&mut self) {
        let label = self.label();
        let place = label.origin + point(px(8.0), label.size.height / 2.0);
        self.cx.simulate_click(place, Modifiers::none());
        self.cx.run_until_parked();
    }

    pub fn ask_in_palette(&mut self, command: &str) {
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
    assert!(!shown.contains(&"Remove box"));
    shelf.cx.simulate_input("war");
    shelf.strike("enter");
    assert!(!shelf.has("palette"));
    assert!(shelf.is_boxed_as(BoxStyleRef::Warning));
    shelf.strike("x");
    assert_eq!(shelf.written(), "xtext");
    shelf.strike(CHOOSE);
    let warning = ("Warning".to_owned(), "current".to_owned());
    assert!(shelf.offered_titles().contains(&warning));
    shelf.cx.simulate_input("remove box");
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
    shelf.ask_in_palette("box colour");
    let titles = shelf.offered_titles();
    assert_eq!(titles.len(), 8);
    assert_eq!(titles[0], ("As in the style".into(), "current".into()));
    shelf.cx.simulate_input("purple");
    shelf.strike("enter");
    let color = shelf.of_callout(attribute::CALLOUT_COLOR);
    assert_eq!(color.as_deref(), Some("purple"));
    shelf.ask_in_palette("box colour");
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
    shelf.ask_in_palette("box label");
    assert!(shelf.has(FIELD));
    shelf.cx.simulate_input("Aside");
    shelf.strike("enter");
    assert!(has_label(&mut shelf));
    finish(&mut shelf);
}

const OPEN_STYLES: &str = "Edit box styles…";
const SAMPLE: &str =
    "The storm had passed by morning, and the lighthouse stood quiet above the bay.";

impl Shelf {
    fn box_styles(&mut self) -> BoxStyles {
        self.cx.run_until_parked();
        self.cx
            .read(|cx| self.project.read(cx).styles().boxes.clone())
    }

    fn own_box_style(&mut self) -> Option<BoxStyleRef> {
        let styles = self.box_styles();
        let mut keys = styles.keys();
        keys.find(|key| matches!(key, BoxStyleRef::Custom(_)))
    }

    fn box_look(&mut self, style: BoxStyleRef) -> BoxLook {
        self.box_styles().look(style).unwrap()
    }

    fn put_into_box(&mut self, name: &str) {
        self.strike(CHOOSE);
        self.cx.simulate_input(name);
        self.strike("enter");
    }

    fn shows_preview(&mut self, font: &str, label: &str) -> bool {
        let selector = format!("preview-{font}: {label}{SAMPLE}");
        self.has(Box::leak(selector.into_boxed_str()))
    }
}

pub fn in_a_large_window(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    let shelf = in_a_chapter(folder, cx);
    shelf.cx.simulate_resize(size(px(1300.0), px(1000.0)));
    shelf
}

#[gpui::test]
fn the_styles_window_makes_a_box_style_and_changes_the_boxes_that_use_it(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_large_window(&folder, cx);
    shelf.put_into_box("tip");
    shelf.ask_in_palette(OPEN_STYLES);
    assert!(shelf.has("styles-dialog"));
    assert!(shelf.shows_preview("Noto Serif", "Tip: "));
    shelf.point_and_click("New");
    shelf.strike("ctrl-a");
    shelf.cx.simulate_input("Quest");
    shelf.strike("enter");
    let quest = shelf.own_box_style().unwrap();
    assert_eq!(shelf.box_styles().name(quest).as_deref(), Some("Quest"));
    assert_eq!(shelf.box_styles().based_on(quest), Some(BoxStyleRef::Tip));
    assert!(shelf.shows_preview("Noto Serif", "Quest: "));

    let purple = Some(ColorChoice::Named(NamedColor::Purple));
    shelf.point_and_click("field-Background");
    shelf.point_and_click("swatch-Light purple");
    shelf.point_and_click("field-Line colour");
    shelf.point_and_click("swatch-Purple");
    let look = shelf.box_look(quest);
    assert_eq!((look.background, look.edge_color), (purple, purple));
    shelf.point_and_click("styles-field-Label text");
    shelf.cx.simulate_input("Your quest");
    shelf.strike("enter");
    assert!(shelf.shows_preview("Noto Serif", "Your quest: "));
    shelf.point_and_click("styles-Italic");
    assert!(shelf.box_look(quest).italic);
    assert!(shelf.has("styles-changed-Letters"));

    shelf.point_and_click("styles-tab-Paragraph");
    assert!(shelf.has("style-row-Body text"));
    shelf.point_and_click("styles-tab-Box");
    assert!(shelf.has("style-row-Quest"));
    assert!(shelf.shows_preview("Noto Serif", "Note: "));
    let count = shelf.box_styles().keys().count();
    shelf.point_and_click("Delete");
    assert_eq!(shelf.box_styles().keys().count(), count);
    shelf.strike("escape");
    assert!(!shelf.has("styles-dialog"));

    shelf.put_into_box("quest");
    assert!(shelf.is_boxed_as(quest));
    let callout = shelf.callout().unwrap();
    let label = |shelf: &mut Shelf| shelf.view(|view, _, _| view.page().label_of_box(callout));
    assert_eq!(label(&mut shelf).as_deref(), Some("Your quest"));
    shelf.act(|project, _, cx| {
        project.change_styles(
            |styles| {
                styles.boxes.remove(quest);
            },
            cx,
        );
    });
    assert_eq!(label(&mut shelf).as_deref(), Some("Note"));
    let shown = shelf.view(|view, _, _| view.page().box_style());
    assert_eq!(shown, Some(BoxStyleRef::Note));
    finish(&mut shelf);
}

#[gpui::test]
fn the_text_in_boxes_has_its_own_font_and_size_or_those_of_the_paragraph(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_large_window(&folder, cx);
    shelf.ask_in_palette(OPEN_STYLES);
    shelf.point_and_click("styles-font");
    shelf.cx.simulate_input("jetbrains");
    assert!(shelf.shows_preview("JetBrains Mono", "Note: "));
    assert_eq!(shelf.box_styles(), BoxStyles::default());
    shelf.strike("enter");
    let font = shelf.box_look(BoxStyleRef::Note).font;
    assert_eq!(font.as_deref(), Some("JetBrains Mono"));
    shelf.enter_number("styles-field-Size", "14.5");
    assert_eq!(shelf.box_look(BoxStyleRef::Note).size_tenths, Some(145));
    shelf.point_and_click("Font as in the paragraph");
    shelf.point_and_click("Size as in the paragraph");
    let look = shelf.box_look(BoxStyleRef::Note);
    assert_eq!((look.font, look.size_tenths), (None, None));
    shelf.point_and_click("styles-field-Edge line");
    shelf.strike("down enter");
    assert_eq!(shelf.box_look(BoxStyleRef::Note).edge, BoxEdge::Sides);
    shelf.point_and_click("styles-field-Label");
    shelf.strike("down enter");
    assert!(!shelf.box_look(BoxStyleRef::Note).labelled);
    assert!(shelf.shows_preview("Noto Serif", ""));
    shelf.point_and_click("Revert to default");
    assert_eq!(
        shelf.box_look(BoxStyleRef::Note),
        BoxStyles::default().look(BoxStyleRef::Note).unwrap()
    );
    finish(&mut shelf);
}

#[gpui::test]
fn what_is_typed_counts_for_the_box_style_it_was_typed_for(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_large_window(&folder, cx);
    shelf.ask_in_palette(OPEN_STYLES);
    shelf.point_and_click("styles-field-Label text");
    shelf.cx.simulate_input("Mind this");
    shelf.point_and_click("style-row-Tip");
    let label = shelf.box_look(BoxStyleRef::Note).label;
    assert_eq!(label.as_deref(), Some("Mind this"));
    assert_eq!(shelf.box_look(BoxStyleRef::Tip).label, None);
    shelf.point_and_click("styles-field-Size");
    shelf.strike("ctrl-a");
    shelf.cx.simulate_input("20");
    shelf.point_and_click("styles-tab-Paragraph");
    assert_eq!(shelf.box_look(BoxStyleRef::Tip).size_tenths, Some(200));
    finish(&mut shelf);
}

#[gpui::test]
fn the_box_tab_shows_and_changes_the_box_around_the_caret(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_large_window(&folder, cx);
    shelf.cx.simulate_resize(size(px(1300.0), px(2200.0)));
    shelf.strike("ctrl-alt-shift-l");
    assert!(!shelf.has("tool-settingsBox"));
    shelf.view(|view, window, cx| {
        let boxed = EditorCommand::Box(BoxCommand::Toggle(BoxStyleRef::Note));
        view.format(window, cx, |page| page.run(boxed));
    });
    assert_eq!(shelf.tab(), "Box");
    shelf.point_and_click("field-Box style");
    shelf.strike("down enter");
    assert!(shelf.is_boxed_as(BoxStyleRef::Tip));
    shelf.point_and_click("field-Own colour");
    shelf.point_and_click("swatch-Purple");
    let color = shelf.of_callout(attribute::CALLOUT_COLOR);
    assert_eq!(color.as_deref(), Some("purple"));
    shelf.point_and_click("field-Own colour");
    shelf.point_and_click("swatch-As in the box style");
    assert_eq!(shelf.of_callout(attribute::CALLOUT_COLOR), None);
    shelf.point_and_click("field-Label");
    shelf.strike("ctrl-a");
    shelf.cx.simulate_input("Secret");
    shelf.strike("enter");
    let title = shelf.of_callout(attribute::CALLOUT_TITLE);
    assert_eq!(title.as_deref(), Some("Secret"));
    shelf.point_and_click("action-editor.callout.styles");
    assert!(shelf.has("style-row-Tip"));
    assert!(shelf.shows_preview("Noto Serif", "Tip: "));
    finish(&mut shelf);
}

#[gpui::test]
fn the_box_tab_leaves_with_the_box_and_returns_the_keyboard_to_the_text(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_large_window(&folder, cx);
    shelf.put_into_box("tip");
    shelf.command("editor.callout.properties");
    assert_eq!(shelf.tab(), "Box");
    shelf.point_and_click("field-Label");
    shelf.cx.simulate_input("half");
    shelf.command("editor.callout.remove");
    assert!(!shelf.is_boxed_as(BoxStyleRef::Tip));
    assert!(!shelf.has("tool-settingsBox"));
    assert_eq!(shelf.tab(), "Page");
    assert!(shelf.is_text_focused());
    finish(&mut shelf);
}
