use crate::menus::finish;
use crate::shelf::{Shelf, TestFolder};
use gpui::{Modifiers, MouseButton, TestAppContext, point, px, size};
use odist_app::editor::{EditorCommand, Formatting, Page};
use odist_core::style::{LineSpacingRule, ParagraphLook};
use odist_core::{Alignment, Look, Position, Selection, StyleRef, attribute};
use serde_json::json;

const SWITCH: &str = "ctrl-alt-shift-l";

impl Shelf {
    pub fn on_page<T>(&mut self, read: impl FnOnce(&Page) -> T) -> T {
        self.cx.run_until_parked();
        self.cx.read(|cx| {
            let chapter = self.project.read(cx).current().unwrap().read(cx);
            read(chapter.view().read(cx).page())
        })
    }

    fn now(&mut self) -> Formatting {
        self.on_page(Page::formatting)
    }

    pub fn look_of(&mut self, style: StyleRef) -> ParagraphLook {
        self.on_page(|page| page.styles().paragraph(style).clone())
    }

    fn own(&mut self, name: &str) -> Option<serde_json::Value> {
        self.on_page(|page| {
            let node = page.document().node(page.selection().caret.node).unwrap();
            node.attributes.get(name).cloned()
        })
    }

    pub fn select_text(&mut self, from: u32, to: u32) {
        let node = self.on_page(|page| page.selection().caret.node);
        self.act(move |project, window, cx| {
            let view = project.current().unwrap().read(cx).view().clone();
            view.update(cx, |view, cx| {
                view.format(window, cx, |page| {
                    page.select(Selection {
                        anchor: Position::new(node, from),
                        caret: Position::new(node, to),
                    });
                    Ok(())
                });
            });
        });
        self.cx.run_until_parked();
    }

    pub fn enter_number(&mut self, field: &'static str, number: &str) {
        self.point_and_click(field);
        self.strike("ctrl-a");
        self.cx.simulate_input(number);
        self.strike("enter");
    }

    fn heading(&mut self) -> &'static str {
        if self.has("settings-heading-Text") {
            "Text"
        } else {
            "Page"
        }
    }
}

fn open(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    folder.write("One", "small and big words");
    let mut shelf = Shelf::in_main_window(folder, cx);
    shelf.open_book(folder);
    shelf.cx.simulate_resize(size(px(1300.0), px(2200.0)));
    shelf
}

#[gpui::test]
fn the_panel_shows_the_text_tab_while_text_is_selected(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    shelf.strike(SWITCH);
    assert_eq!(shelf.heading(), "Page");
    shelf.select_text(0, 5);
    assert_eq!(shelf.heading(), "Text");
    shelf.select_text(2, 2);
    assert_eq!(shelf.heading(), "Page");
    shelf.point_and_click("tool-settingsText");
    shelf.select_text(0, 5);
    shelf.select_text(2, 2);
    assert_eq!(shelf.heading(), "Text");
    shelf.point_and_click("tool-settingsPage");
    shelf.point_and_click("tool-settingsMore");
    shelf.point_and_click("option-view.panelFollowsCursor.toggle");
    shelf.select_text(0, 5);
    assert_eq!(shelf.heading(), "Page");
    finish(&mut shelf);
}

#[gpui::test]
fn the_text_tab_comes_only_when_the_mouse_is_released(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    shelf.strike(SWITCH);
    let top = shelf.area("toolbar").unwrap().bottom();
    let start = point(px(240.0), top + px(125.0));
    let end = start + point(px(80.0), px(0.0));
    let none = Modifiers::none();
    shelf.cx.simulate_mouse_down(start, MouseButton::Left, none);
    shelf.cx.simulate_mouse_move(end, MouseButton::Left, none);
    let is_selected = |page: &Page| !page.selection().is_empty();
    assert!(shelf.on_page(is_selected));
    assert_eq!(shelf.heading(), "Page");
    shelf.cx.simulate_mouse_up(end, MouseButton::Left, none);
    assert_eq!(shelf.heading(), "Text");
    finish(&mut shelf);
}

#[gpui::test]
fn the_text_tab_changes_the_selected_text(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    let before = shelf.look_of(StyleRef::Body);
    shelf.select_text(10, 13);
    shelf.strike(SWITCH);
    shelf.point_and_click("text-editor.format.bold");
    shelf.point_and_click("text-editor.align.center");
    shelf.point_and_click("text-editor.columns.2");
    shelf.enter_number("field-Size", "24");
    let now = shelf.now();
    assert!(now.look.contains(Look::BOLD));
    assert_eq!((now.size, now.columns), (Some(24.0), Some(2)));
    assert_eq!(now.alignment, Alignment::Center);
    assert_eq!(shelf.look_of(StyleRef::Body), before);

    shelf.select_text(6, 13);
    assert_eq!(shelf.now().size, None);
    shelf.point_and_click("field-Size");
    shelf.strike("escape");
    assert_eq!(shelf.now().size, None);
    shelf.point_and_click("Clear formatting");
    assert!(!shelf.now().has_own_marks);
    assert_eq!(shelf.written().trim_end(), "small and big words");
    finish(&mut shelf);
}

#[gpui::test]
fn fonts_and_colours_are_chosen_in_the_text_tab(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    shelf.select_text(0, 5);
    shelf.strike(SWITCH);
    shelf.point_and_click("font-of-text");
    shelf.cx.simulate_input("JetBrains Mono");
    shelf.strike("enter");
    assert_eq!(shelf.now().font.as_deref(), Some("JetBrains Mono"));
    shelf.point_and_click("field-Colour");
    shelf.strike("right enter");
    assert_ne!(shelf.now().color, odist_app::editor::Shared::None);
    shelf.point_and_click("style-font");
    shelf.cx.simulate_input("JetBrains Mono");
    shelf.strike("enter");
    let body = shelf.look_of(StyleRef::Body);
    assert_eq!(&*body.font_family, "JetBrains Mono");
    finish(&mut shelf);
}

#[gpui::test]
fn a_paragraph_gets_spacing_and_indents_of_its_own(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    shelf.select_text(0, 5);
    shelf.strike(SWITCH);
    shelf.enter_number("field-Indent before", "36");
    shelf.enter_number("field-First line", "-18");
    assert_eq!(shelf.own(attribute::INDENT_START), Some(json!(36)));
    assert_eq!(shelf.own(attribute::FIRST_LINE_INDENT), Some(json!(-18)));
    shelf.point_and_click("field-Line spacing");
    shelf.strike("down down enter");
    assert_eq!(
        shelf.own(attribute::LINE_SPACING_MODE),
        Some(json!("exactly"))
    );
    shelf.enter_number("field-Spacing", "20,5 pt");
    assert_eq!(shelf.own(attribute::LINE_SPACING), Some(json!(20.5)));
    shelf.point_and_click("As in the style");
    assert!(!shelf.on_page(Page::has_own_paragraph_values));
    finish(&mut shelf);
}

#[gpui::test]
fn the_style_of_the_text_is_changed_and_reset_in_the_text_tab(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    let title = EditorCommand::called("editor.style.apply.title").unwrap();
    shelf.act(move |project, window, cx| {
        let view = project.current().unwrap().read(cx).view().clone();
        view.update(cx, |view, cx| {
            view.format(window, cx, |page| page.run(title));
        });
    });
    let usual = shelf.look_of(StyleRef::Title);
    let body = shelf.look_of(StyleRef::Body);
    shelf.select_text(0, 5);
    shelf.strike(SWITCH);
    shelf.enter_number("style-field-Size", "30");
    shelf.enter_number("style-field-Proportion", "150");
    shelf.point_and_click("style-Italic");
    shelf.point_and_click("style-field-Starts on");
    shelf.strike("down enter");
    let changed = shelf.look_of(StyleRef::Title);
    assert_eq!((changed.font_size, changed.italic), (30.0, true));
    assert_eq!(changed.line_spacing.rule, LineSpacingRule::Proportional);
    assert_eq!(changed.line_spacing.value, 1.5);
    assert!(changed.starts_page);
    assert_eq!(shelf.look_of(StyleRef::Body), body);
    shelf.point_and_click("tool-settingsMore");
    shelf.point_and_click("option-editor.style.reset");
    assert_eq!(shelf.look_of(StyleRef::Title), usual);
    finish(&mut shelf);
}

#[gpui::test]
fn tab_reaches_every_field_and_escape_returns_to_the_text(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    shelf.strike(SWITCH);
    shelf.strike("tab tab tab up");
    let setup = shelf
        .cx
        .read(|cx| shelf.project.read(cx).page_setup().clone());
    assert_eq!(setup.margins.top, 26.4);
    shelf.strike("shift-tab shift-tab shift-tab");
    shelf.strike("escape");
    assert!(!shelf.has("settings"));

    shelf.select_text(0, 5);
    shelf.strike(SWITCH);
    shelf.strike("tab up tab");
    shelf.press("enter");
    let now = shelf.now();
    assert_eq!(now.size, Some(13.0));
    assert!(now.look.contains(Look::BOLD));
    shelf.strike("escape");
    assert!(shelf.has("settings"));
    shelf.strike("x");
    assert_eq!(shelf.written().trim_end(), "x and big words");
    finish(&mut shelf);
}

#[gpui::test]
fn a_typed_number_counts_for_the_text_that_was_selected(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    shelf.select_text(0, 5);
    shelf.strike(SWITCH);
    shelf.point_and_click("field-Size");
    shelf.strike("ctrl-a");
    shelf.cx.simulate_input("20");
    let panel = shelf.area("settings").unwrap();
    let beside = point(panel.left() - px(60.0), px(1500.0));
    shelf.cx.simulate_click(beside, Modifiers::none());
    shelf.select_text(0, 5);
    assert_eq!(shelf.now().size, Some(20.0));
    shelf.select_text(6, 9);
    assert_eq!(shelf.now().size, Some(12.0));
    finish(&mut shelf);
}

#[gpui::test]
fn tab_scrolls_to_the_fields_below_and_marks_show_what_a_style_changes(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    shelf.cx.simulate_resize(size(px(1300.0), px(500.0)));
    shelf.select_text(0, 5);
    shelf.strike(SWITCH);
    let form = shelf.area("settings-form").unwrap();
    assert!(shelf.area("style-font").unwrap().top() > form.bottom());
    shelf.strike("shift-tab shift-tab");
    for _ in 0..60 {
        shelf.strike("tab");
        if shelf.area("style-font").unwrap().bottom() <= form.bottom() {
            break;
        }
    }
    assert!(shelf.area("style-font").unwrap().bottom() <= form.bottom());
    assert!(shelf.has("style-usual-Size"));
    shelf.strike("tab up");
    assert!(shelf.has("style-changed-Size"));
    finish(&mut shelf);
}

#[gpui::test]
fn the_text_tab_leads_to_all_styles(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    shelf.select_text(0, 5);
    shelf.strike(SWITCH);
    shelf.point_and_click("All styles…");
    assert!(shelf.has("styles-dialog"));
    shelf.strike("escape");
    assert!(!shelf.has("styles-dialog"));
    assert!(shelf.has("settings"));
    finish(&mut shelf);
}
