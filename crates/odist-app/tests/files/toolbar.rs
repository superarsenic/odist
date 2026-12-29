use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::{Decorations, Modifiers, TestAppContext, Tiling, point, px, size};
use odist_app::editor::{Formatting, Page, Shared};
use odist_core::{
    ColorChoice, Document, Id, ListItem, ListKind, NamedColor, Position, Selection, StyleRef,
};

const RED: Shared<ColorChoice> = Shared::Every(ColorChoice::Named(NamedColor::Red));
const GREEN: Shared<ColorChoice> = Shared::Every(ColorChoice::Named(NamedColor::Green));

impl Shelf {
    fn page<R>(&mut self, look: impl FnOnce(&Page) -> R) -> R {
        self.cx.run_until_parked();
        self.cx.read(|cx| {
            let chapter = self.project.read(cx).current().unwrap().read(cx);
            look(chapter.view().read(cx).page())
        })
    }

    pub fn formatting(&mut self) -> Formatting {
        self.page(Page::formatting)
    }

    fn document(&mut self) -> Document {
        self.page(|page| page.document().clone())
    }

    fn overlapping_tools(&mut self) -> Vec<String> {
        let mut wrong = Vec::new();
        for step in 0..80u16 {
            let width = 360.0 + 20.0 * f32::from(step);
            self.resize(width);
            let names = [
                "tool-view.sidebar.toggle",
                "tool-editor.undo",
                "tool-editorOptions",
                "tool-styles",
                "tool-fonts",
                "tool-sizes",
                "textTools",
                "tool-view.moreTools.toggle",
                "tool-editor.find",
                "tool-view.pageSetup.toggle",
                "tool-view.theme.toggle",
            ];
            let bar = self.area("toolbar").unwrap();
            let areas: Vec<_> = names
                .iter()
                .filter_map(|name| Some((*name, self.area(name)?)))
                .collect();
            for (index, (name, area)) in areas.iter().enumerate() {
                if area.left() < bar.left() || area.right() > bar.right() {
                    wrong.push(format!("{width}: {name} leaves the bar"));
                }
                for (other, beside) in &areas[index + 1..] {
                    if area.intersects(beside) {
                        wrong.push(format!("{width}: {name} and {other}"));
                    }
                }
            }
        }
        wrong
    }

    pub fn select(&mut self, from: u32, to: u32) {
        self.cx.update(|window, cx| {
            let chapter = self.project.read(cx).current().unwrap().clone();
            let view = chapter.read(cx).view().clone();
            view.update(cx, |view, cx| {
                view.with_page(window, cx, |page| {
                    let node: Id = page.document().first_block().unwrap().id;
                    page.select(Selection {
                        anchor: Position::new(node, from),
                        caret: Position::new(node, to),
                    });
                });
            });
        });
    }

    pub fn resize(&mut self, width: f32) {
        self.cx.simulate_resize(size(px(width), px(800.0)));
    }
}

fn is_centred(shelf: &mut Shelf) {
    let start = shelf.area("tool-editor.undo").unwrap().left();
    let end = shelf.area("insertTools").unwrap().right();
    assert!(((start + end) / 2.0 - px(950.0)).abs() < px(2.0));
}

#[gpui::test]
fn the_formatting_tools_are_centred_between_the_sides(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.resize(1900.0);
    assert!(!shelf.has("tool-editor.vim.toggle"));
    assert!(!shelf.has("tool-editorOptions"));
    is_centred(&mut shelf);
    shelf.strike("ctrl-alt-shift-v");
    is_centred(&mut shelf);
    let mut left = |name| shelf.area(name).unwrap().left();
    let order = [
        "tool-view.sidebar.toggle",
        "tool-editor.undo",
        "tool-editor.redo",
        "tool-editor.vim.toggle",
        "tool-editorOptions",
        "tool-styles",
        "tool-fonts",
        "tool-sizes",
        "textTools",
        "tool-view.pageSetup.toggle",
        "tool-view.theme.toggle",
    ];
    for pair in order.windows(2) {
        assert!(left(pair[0]) < left(pair[1]), "{pair:?}");
    }
    finish(&mut shelf);
}

#[gpui::test]
fn tools_that_do_not_fit_move_to_a_second_row(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.resize(1900.0);
    assert!(shelf.has("insertTools"));
    assert!(!shelf.has("tool-view.moreTools.toggle"));
    shelf.resize(800.0);
    assert!(shelf.has("textTools"));
    assert!(!shelf.has("moreTextTools"));
    let height = shelf.area("toolbar").unwrap().size.height;
    shelf.point_and_click("tool-view.moreTools.toggle");
    assert!(shelf.has("moreTextTools"));
    assert!(shelf.area("toolbar").unwrap().size.height > height + px(25.0));
    shelf.select(0, 4);
    shelf.point_and_click("tool-editor.format.superscript");
    let look = shelf.formatting().look;
    assert!(look.contains(odist_core::Look::SUPERSCRIPT));
    shelf.point_and_click("tool-view.moreTools.toggle");
    assert!(!shelf.has("moreTextTools"));
    assert_eq!(shelf.area("toolbar").unwrap().size.height, height);
    finish(&mut shelf);
}

#[gpui::test]
fn a_tool_works_on_the_text_and_leaves_it_the_keyboard(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    let before = shelf.document();
    shelf.point_and_click("tool-editor.undo");
    assert_eq!(shelf.document(), before);
    shelf.point_and_click("tool-editor.format.bold");
    shelf.strike("x");
    shelf.select(0, 1);
    assert!(shelf.formatting().look.contains(odist_core::Look::BOLD));
    shelf.point_and_click("tool-editor.undo");
    assert_eq!(shelf.written().trim_end(), "text");
    finish(&mut shelf);
}

#[gpui::test]
fn a_style_is_chosen_by_mouse_and_by_keyboard(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    assert!(shelf.has("shown-styles-Body text"));
    shelf.point_and_click("tool-styles");
    shelf.point_and_click("choice-Heading 2");
    assert_eq!(shelf.formatting().style, StyleRef::Heading(2));
    assert!(shelf.has("shown-styles-Heading 2"));
    assert!(!shelf.has("chooser"));
    shelf.point_and_click("tool-styles");
    shelf.strike("down enter");
    assert_eq!(shelf.formatting().style, StyleRef::Heading(3));
    shelf.strike("x");
    assert_eq!(shelf.written().trim_end(), "xtext");
    finish(&mut shelf);
}

#[gpui::test]
fn a_font_is_searched_and_given_to_the_selected_text(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    let unformatted = shelf.document();
    assert!(shelf.has("shown-fonts-Noto Serif"));
    shelf.select(0, 2);
    shelf.point_and_click("tool-fonts");
    shelf.cx.simulate_input("mono jet");
    shelf.strike("enter");
    assert!(shelf.has("shown-fonts-JetBrains Mono"));
    assert_eq!(shelf.page(Page::fonts_in_chapter).len(), 1);
    shelf.select(0, 4);
    assert!(shelf.has("shown-fonts-Mixed fonts"));
    shelf.command("editor.format.font");
    shelf.cx.simulate_input("noto serif");
    shelf.strike("enter");
    assert_eq!(
        shelf.document().first_block().unwrap().text(),
        unformatted.first_block().unwrap().text()
    );
    shelf.strike("ctrl-z");
    assert!(shelf.has("shown-fonts-Mixed fonts"));
    finish(&mut shelf);
}

#[gpui::test]
fn the_field_for_a_size_or_font_stays_inside_its_box(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    for tool in ["tool-sizes", "tool-fonts"] {
        shelf.point_and_click(tool);
        let opened = shelf.area("chooser").unwrap();
        let field = shelf.area("chooser-field").unwrap();
        assert!(field.left() > opened.left(), "{tool}");
        assert!(field.right() < opened.right(), "{tool}");
        shelf.strike("escape");
    }
    let button = shelf.area("tool-sizes").unwrap();
    shelf.point_and_click("tool-sizes");
    let opened = shelf.area("chooser").unwrap();
    assert!(opened.size.width <= button.size.width);
    shelf.cx.simulate_input("14.5");
    shelf.strike("enter");
    assert!(shelf.has("shown-sizes-14.5"));
    finish(&mut shelf);
}

#[gpui::test]
fn the_list_closes_with_its_button_outside_and_with_escape(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    for tool in ["tool-styles", "tool-fonts"] {
        shelf.point_and_click(tool);
        assert!(shelf.has("chooser"));
        shelf.point_and_click(tool);
        assert!(!shelf.has("chooser"));
        shelf.point_and_click(tool);
        shelf
            .cx
            .simulate_click(point(px(20.0), px(560.0)), Modifiers::none());
        assert!(!shelf.has("chooser"));
        shelf.point_and_click(tool);
        shelf.strike("escape");
        assert!(!shelf.has("chooser"));
    }
    shelf.strike("ctrl-a x");
    assert_eq!(shelf.written().trim_end(), "x");
    finish(&mut shelf);
}

#[gpui::test]
fn the_text_size_is_typed_chosen_and_stepped(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    const ROOM_FOR_100_5: f32 = 34.0;
    let shown = shelf.area("shown-sizes-12").unwrap();
    assert!(shown.size.width >= px(ROOM_FOR_100_5), "{shown:?}");
    shelf.select(0, 2);
    shelf.point_and_click("tool-sizes");
    shelf.cx.simulate_input("13.5");
    shelf.strike("enter");
    assert_eq!(shelf.formatting().size, Some(13.5));
    shelf.point_and_click("tool-sizes");
    shelf.cx.simulate_input("30");
    shelf.strike("escape");
    assert_eq!(shelf.formatting().size, Some(13.5));
    shelf.point_and_click("tool-sizes");
    shelf.point_and_click("choice-24");
    assert!(shelf.has("shown-sizes-24"));

    shelf.select(0, 4);
    assert_eq!(shelf.formatting().size, None);
    let mixed = shelf.document();
    shelf.point_and_click("tool-sizes");
    shelf.strike("enter");
    assert_eq!(shelf.document(), mixed);
    shelf.point_and_click("tool-sizes");
    shelf.cx.simulate_input("999");
    shelf.strike("tab");
    assert_eq!(shelf.formatting().size, Some(400.0));
    shelf.point_and_click("tool-sizes");
    shelf.cx.simulate_input("12");
    shelf.strike("down enter");
    assert_eq!(shelf.formatting().size, Some(14.0));
    shelf.point_and_click("tool-sizes");
    shelf.cx.simulate_input("12");
    shelf.strike("enter");
    let document = shelf.document();
    let block = document.first_block().unwrap();
    assert!(
        block
            .text()
            .unwrap()
            .runs()
            .iter()
            .all(|run| run.marks.size_tenths.is_none())
    );
    finish(&mut shelf);
}

#[gpui::test]
fn colours_are_chosen_by_mouse_by_keyboard_and_by_code(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.resize(1900.0);
    shelf.select(0, 2);
    shelf.point_and_click("tool-text-colors");
    shelf.point_and_click("swatch-Red");
    assert_eq!(shelf.formatting().color, RED);
    shelf.point_and_click("tool-highlights");
    shelf.strike("right right right right right enter");
    assert_eq!(shelf.formatting().highlight, GREEN);
    shelf.select(0, 4);
    assert_eq!(shelf.formatting().color, Shared::Mixed);
    shelf.point_and_click("tool-text-colors");
    shelf.strike("tab");
    shelf.cx.simulate_input("#12ab34");
    shelf.strike("enter");
    let exact = ColorChoice::from_text("#12ab34").unwrap();
    assert_eq!(shelf.formatting().color, Shared::Every(exact));
    shelf.point_and_click("tool-text-colors");
    shelf.point_and_click("swatch-Automatic");
    assert_eq!(shelf.formatting().color, Shared::None);
    assert!(!shelf.has("colors"));
    finish(&mut shelf);
}

#[gpui::test]
fn hidden_colours_come_into_sight_when_a_command_opens_them(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.resize(800.0);
    assert!(!shelf.has("tool-text-colors"));
    shelf.strike("ctrl-shift-p");
    shelf.cx.simulate_input("choose a text colour");
    shelf.strike("enter");
    assert!(shelf.has("colors"));
    assert!(shelf.has("tool-text-colors"));
    shelf.strike("escape");
    assert!(!shelf.has("colors"));
    finish(&mut shelf);
}

#[gpui::test]
fn the_list_buttons_switch_the_list_at_the_caret(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.resize(1900.0);
    let list = |shelf: &mut Shelf| shelf.page(|page| page.document().first_block().unwrap().list());
    let kinds = [
        ("tool-editor.list.bullet", ListKind::Bullet),
        ("tool-editor.list.number", ListKind::Number),
        ("tool-editor.list.task", ListKind::Task),
    ];
    for (tool, kind) in kinds {
        shelf.point_and_click(tool);
        assert_eq!(list(&mut shelf), Some(ListItem::new(kind, 0)), "{tool}");
    }
    shelf.point_and_click("tool-editor.list.indent");
    assert_eq!(list(&mut shelf).unwrap().level, 1);
    shelf.point_and_click("tool-editor.list.outdent");
    assert_eq!(list(&mut shelf).unwrap().level, 0);
    shelf.point_and_click("tool-editor.list.task");
    assert_eq!(list(&mut shelf), None);
    finish(&mut shelf);
}

#[gpui::test]
fn the_text_tools_get_a_row_of_their_own_in_a_narrow_window(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.resize(900.0);
    let height = shelf.area("toolbar").unwrap().size.height;
    assert!(!shelf.has("text-tools"));
    shelf.resize(600.0);
    let undo = shelf.area("tool-editor.undo").unwrap();
    for name in ["tool-styles", "tool-fonts", "tool-sizes", "textTools"] {
        assert!(shelf.area(name).unwrap().top() > undo.bottom(), "{name}");
    }
    for name in ["tool-view.sidebar.toggle", "tool-view.theme.toggle"] {
        assert_eq!(shelf.area(name).unwrap().top(), undo.top(), "{name}");
    }
    assert!(shelf.area("toolbar").unwrap().size.height > height + px(25.0));
    shelf.point_and_click("tool-styles");
    shelf.point_and_click("choice-Heading 2");
    assert_eq!(shelf.formatting().style, StyleRef::Heading(2));
    shelf.point_and_click("tool-view.moreTools.toggle");
    let below = shelf.area("more-tools").unwrap();
    assert!(below.top() >= shelf.area("textTools").unwrap().bottom());
    shelf.resize(900.0);
    shelf.point_and_click("tool-view.moreTools.toggle");
    assert_eq!(shelf.area("toolbar").unwrap().size.height, height);
    finish(&mut shelf);
}

#[gpui::test]
fn the_tools_never_overlap_in_any_window(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.command("app.extensions.review");
    let wrong = shelf.overlapping_tools();
    assert!(wrong.is_empty(), "{wrong:#?}");
    finish(&mut shelf);
}

#[gpui::test]
fn the_tools_never_overlap_inside_the_shadow_of_the_window(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.command("app.extensions.review");
    let tiling = Tiling::default();
    let window = shelf.cx.update(|window, _| window.window_handle());
    shelf
        .cx
        .simulate_window_decorations_change(window, Decorations::Client { tiling });
    let wrong = shelf.overlapping_tools();
    assert!(wrong.is_empty(), "{wrong:#?}");
    finish(&mut shelf);
}

#[gpui::test]
fn the_hint_of_the_style_list_names_the_shortcuts_of_styles(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.point_at("tool-styles");
    assert!(shelf.has("hint-Paragraph style  (Alt+T title, Alt+1 to Alt+6 headings, Alt+0 body)"));
    finish(&mut shelf);
}

#[gpui::test]
fn find_and_comment_have_a_button_only_where_the_other_tools_keep_their_room(
    cx: &mut TestAppContext,
) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.resize(1400.0);
    assert!(shelf.has("tool-editor.find") && !shelf.has("tool-editor.comment.add"));
    shelf.command("app.extensions.review");
    assert!(shelf.has("tool-editor.comment.add"));
    for width in [1000.0, 1200.0] {
        shelf.resize(width);
        assert!(shelf.has("tool-text-colors"), "{width}");
        assert_eq!(shelf.has("tool-editor.find"), width >= 1200.0);
    }
    shelf.point_and_click("tool-editor.find");
    assert!(shelf.has("find-bar"));
    finish(&mut shelf);
}
