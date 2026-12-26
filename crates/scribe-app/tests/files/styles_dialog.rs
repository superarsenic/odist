use crate::menus::finish;
use crate::shelf::{Shelf, TestFolder};
use gpui::{TestAppContext, px, size};
use scribe_app::editor::{EditorCommand, Page};
use scribe_core::StyleRef;
use scribe_core::style::{ParagraphLook, Styles};

const OPEN: &str = "ctrl-alt-s";
const CHOOSE: &str = "tool-styles";
const TEXT: &str = "The storm had passed by morning";

fn open(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    folder.write("One", TEXT);
    let mut shelf = Shelf::in_main_window(folder, cx);
    shelf.open_book(folder);
    shelf.cx.simulate_resize(size(px(1300.0), px(900.0)));
    shelf
}

impl Shelf {
    fn styles(&mut self) -> Styles {
        self.cx.run_until_parked();
        self.cx.read(|cx| self.project.read(cx).styles().clone())
    }

    fn is_usual(&mut self) -> bool {
        self.styles() == Styles::default()
    }

    fn apply(&mut self, style: StyleRef) {
        self.act(move |project, window, cx| {
            let view = project.current().unwrap().read(cx).view().clone();
            view.update(cx, |view, cx| {
                view.format(window, cx, |page| {
                    page.run(EditorCommand::ApplyStyle(style))
                });
            });
        });
    }

    fn own_style(&mut self) -> Option<StyleRef> {
        let styles = self.styles();
        let mut keys = styles.paragraphs.keys();
        keys.find(|key| matches!(key, StyleRef::Custom(_)))
    }
}

#[gpui::test]
fn the_dialog_changes_adds_deletes_and_reverts_styles(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    let heading = StyleRef::Heading(1);
    shelf.apply(heading);
    let usual = shelf.look_of(heading);
    shelf.strike(OPEN);
    assert!(shelf.has("preview-Noto Serif: The storm had passed by morning"));
    shelf.point_and_click("styles-Increase: Size");
    shelf.point_and_click("styles-Italic");
    let changed = shelf.look_of(heading);
    assert!((changed.font_size - usual.font_size - 1.0).abs() < 0.06);
    assert!(changed.italic);
    assert_eq!(shelf.look_of(StyleRef::Body), ParagraphLook::default());
    assert!(shelf.has("changed-style-Heading 1"));
    assert!(shelf.has("styles-changed-Letters"));
    shelf.point_and_click("Revert to default");
    assert!(shelf.is_usual());
    assert!(!shelf.has("changed-style-Heading 1"));

    shelf.point_and_click("Delete");
    assert!(!shelf.styles().paragraphs.contains(heading));
    assert_eq!(shelf.on_page(Page::displayed_style), StyleRef::Body);
    shelf.point_and_click("styles-Bold");
    assert_ne!(
        shelf.look_of(StyleRef::Heading(2)).bold,
        Styles::default()
            .paragraphs
            .look(StyleRef::Heading(2))
            .unwrap()
            .bold
    );
    shelf.point_and_click("styles-Bold");
    shelf.point_and_click("Restore Heading 1");
    assert_eq!(shelf.on_page(Page::displayed_style), heading);
    shelf.point_and_click("Undo changes");
    assert!(shelf.is_usual());

    shelf.point_and_click("style-row-Heading 1");
    shelf.point_and_click("New");
    shelf.strike("ctrl-a");
    shelf.cx.simulate_input("Part");
    shelf.strike("enter");
    let part = shelf.own_style().unwrap();
    let paragraphs = shelf.styles().paragraphs;
    assert_eq!(paragraphs.name(part).as_deref(), Some("Part"));
    assert_eq!(paragraphs.based_on(part), Some(heading));
    assert!(shelf.has("style-row-Part"));
    shelf.point_and_click("Done");
    assert!(!shelf.has("styles-dialog"));

    shelf.apply(part);
    assert!(shelf.has("shown-styles-Part"));
    shelf.strike(OPEN);
    shelf.point_and_click("Delete");
    assert_eq!(shelf.own_style(), None);
    shelf.point_and_click("Undo changes");
    assert_eq!(shelf.own_style(), Some(part));
    shelf.point_and_click("style-row-Body text");
    shelf.point_and_click("styles-Italic");
    shelf.point_and_click("Revert all styles");
    assert_eq!(shelf.look_of(StyleRef::Body), ParagraphLook::default());
    assert_eq!(shelf.own_style(), Some(part));
    shelf.strike("escape");
    assert!(!shelf.has("styles-dialog"));
    shelf.strike("ctrl-end");
    shelf.cx.simulate_input("!");
    assert_eq!(shelf.written().trim_end(), format!("{TEXT}!"));
    finish(&mut shelf);
}

#[gpui::test]
fn a_font_is_shown_in_the_preview_before_it_is_chosen(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    shelf.strike(OPEN);
    shelf.point_and_click("styles-font");
    shelf.cx.simulate_input("jetbrains");
    let shown = "preview-JetBrains Mono: The storm had passed by morning";
    assert!(shelf.has(shown));
    assert!(shelf.is_usual());
    shelf.strike("escape");
    assert!(shelf.has("preview-Noto Serif: The storm had passed by morning"));
    assert!(shelf.has("styles-dialog"));
    shelf.point_and_click("styles-font");
    shelf.cx.simulate_input("jetbrains");
    shelf.strike("enter");
    let body = shelf.look_of(StyleRef::Body);
    assert_eq!(&*body.font_family, "JetBrains Mono");
    assert!(shelf.has(shown));
    finish(&mut shelf);
}

#[gpui::test]
fn the_dialog_works_by_keyboard_and_keeps_the_focus(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    shelf.cx.simulate_resize(size(px(800.0), px(460.0)));
    shelf.strike(OPEN);
    let form = shelf.area("styles-form").unwrap();
    assert!(shelf.area("styles-field-Alignment").unwrap().bottom() > form.bottom());
    shelf.strike("down down");
    assert!(shelf.has("preview-Noto Serif: The Lighthouse at the End of the Road"));
    let mut was_alignment_shown = false;
    for _ in 0..80 {
        shelf.strike("tab");
        let alignment = shelf.area("styles-field-Alignment").unwrap();
        was_alignment_shown |= alignment.bottom() <= form.bottom();
        assert!(shelf.has("styles-dialog"));
    }
    assert!(was_alignment_shown);
    shelf.cx.simulate_input("x");
    shelf.strike("escape");
    assert_eq!(shelf.written().trim_end(), TEXT);
    finish(&mut shelf);
}

#[gpui::test]
fn what_is_typed_counts_for_the_style_it_was_typed_for(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    shelf.strike(OPEN);
    shelf.point_and_click("New");
    shelf.strike("ctrl-a");
    shelf.cx.simulate_input("Letter");
    shelf.point_and_click("style-row-Quote");
    let own = shelf.own_style().unwrap();
    let name = shelf.styles().paragraphs.name(own);
    assert_eq!(name.as_deref(), Some("Letter"));
    let quote = shelf.look_of(StyleRef::Quote);
    shelf.point_and_click("style-row-Letter");
    shelf.point_and_click("styles-field-Size");
    shelf.strike("ctrl-a");
    shelf.cx.simulate_input("31");
    shelf.point_and_click("style-row-Quote");
    assert_eq!(shelf.look_of(own).font_size, 31.0);
    assert_eq!(shelf.look_of(StyleRef::Quote), quote);
    shelf.point_and_click("styles-field-Size");
    shelf.strike("ctrl-a");
    shelf.cx.simulate_input("17");
    shelf.strike("escape");
    assert!(!shelf.has("styles-dialog"));
    assert_eq!(shelf.look_of(StyleRef::Quote).font_size, 17.0);
    finish(&mut shelf);
}

#[gpui::test]
fn an_own_style_is_based_on_another_one(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    shelf.strike(OPEN);
    assert!(!shelf.has("styles-field-Based on"));
    shelf.point_and_click("New");
    let own = shelf.own_style().unwrap();
    shelf.point_and_click("styles-field-Based on");
    shelf.strike("down enter");
    let paragraphs = shelf.styles().paragraphs;
    let base = paragraphs.based_on(own).unwrap();
    assert_ne!(base, StyleRef::Body);
    assert_eq!(shelf.look_of(own), shelf.look_of(base));
    shelf.point_and_click("New");
    let count = shelf.styles().paragraphs.keys().count();
    assert_eq!(count, Styles::default().paragraphs.keys().count() + 2);
    finish(&mut shelf);
}

#[gpui::test]
fn the_style_list_updates_styles_to_match_the_text(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    shelf.strike("ctrl-a ctrl-i");
    shelf.point_and_click(CHOOSE);
    shelf.point_and_click("update-Body text");
    assert!(shelf.look_of(StyleRef::Body).italic);
    assert!(!shelf.on_page(Page::formatting).has_own_marks);
    assert!(!shelf.has("chooser"));

    shelf.point_and_click(CHOOSE);
    assert!(shelf.has("matching-Body text"));
    shelf.point_and_click("matching-Body text");
    shelf.strike("down alt-enter");
    let style = shelf.on_page(Page::displayed_style);
    assert_ne!(style, StyleRef::Body);
    assert_eq!(shelf.look_of(style), shelf.look_of(StyleRef::Body));

    shelf.point_and_click(CHOOSE);
    shelf.strike("pagedown pagedown pagedown enter");
    assert!(shelf.has("styles-dialog"));
    finish(&mut shelf);
}

#[gpui::test]
fn the_button_for_editing_styles_is_always_in_sight_below_the_list(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    for height in [900.0, 420.0] {
        shelf.cx.simulate_resize(size(px(1300.0), px(height)));
        shelf.point_and_click(CHOOSE);
        let list = shelf.area("chooser").unwrap();
        let first = shelf.area("choice-Body text").unwrap();
        let button = shelf.area("edit-styles").unwrap();
        assert!(button.top() > first.bottom());
        assert!(button.bottom() <= list.bottom());
        assert!(list.bottom() <= px(height));
        shelf.strike("pagedown");
        assert_eq!(shelf.area("edit-styles"), Some(button));
        shelf.point_and_click("edit-styles");
        assert!(shelf.has("styles-dialog"));
        assert!(!shelf.has("chooser"));
        shelf.strike("escape");
    }
    shelf.point_and_click("tool-fonts");
    assert!(!shelf.has("edit-styles"));
    finish(&mut shelf);
}
