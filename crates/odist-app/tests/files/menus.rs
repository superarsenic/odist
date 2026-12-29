use crate::shelf::{Shelf, TestFolder};
use gpui::{Bounds, Modifiers, MouseButton, Pixels, TestAppContext, point, px, size};
use odist_app::files::Project;
use odist_core::ParagraphBreak;
use odist_workspace::Switch;

const TITLES: [&str; 7] = [
    "menu-Odist",
    "menu-File",
    "menu-Edit",
    "menu-View",
    "menu-Insert",
    "menu-Format",
    "menu-Tools",
];

impl Shelf {
    pub fn area(&mut self, name: &'static str) -> Option<Bounds<Pixels>> {
        self.cx.run_until_parked();
        self.cx.debug_bounds(name)
    }

    pub fn has(&mut self, name: &'static str) -> bool {
        self.area(name).is_some()
    }

    pub fn point_and_click(&mut self, name: &'static str) {
        let place = self.area(name).unwrap().center();
        self.cx.simulate_mouse_move(place, None, Modifiers::none());
        self.cx.simulate_click(place, Modifiers::none());
        self.cx.run_until_parked();
    }

    pub fn choose_in_submenu(&mut self, menu: &'static str, option: &'static str) {
        self.open_submenu(menu, option);
        self.strike("right");
        self.point_and_click(option);
    }

    fn open_submenu(&mut self, menu: &'static str, option: &'static str) {
        self.point_and_click(menu);
        for _ in 0..40 {
            self.strike("down");
            if self.has(option) {
                break;
            }
        }
    }

    pub fn strike(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
        self.cx.run_until_parked();
    }

    pub fn is_turned_on(&mut self, switch: Switch) -> bool {
        self.cx.read(|cx| {
            let settings = self.project.read(cx).settings();
            settings.unwrap().is_on(switch)
        })
    }

    pub fn written(&mut self) -> String {
        self.cx.read(|cx| {
            let chapter = self.project.read(cx).current().unwrap().read(cx);
            chapter.view().read(cx).page().document().plain_text()
        })
    }
}

pub fn in_a_chapter(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    folder.write("One", "text");
    let mut shelf = Shelf::in_main_window(folder, cx);
    shelf.open_book(folder);
    shelf
}

pub fn finish(shelf: &mut Shelf) {
    shelf.act(Project::finish);
    shelf.wait_for("everything is closed", |shelf| shelf.is_finished());
}

#[gpui::test]
fn every_menu_opens_below_the_bar_and_closes_with_escape(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    let options = [
        "option-app.quit",
        "option-workspace.newChapter",
        "option-editor.undo",
        "option-view.distractionFree.toggle",
        "option-editor.footnote.insert",
        "option-editor.format.bold",
        "option-editor.vim.toggle",
    ];
    for (title, option) in TITLES.into_iter().zip(options) {
        assert!(!shelf.has(option), "{option}");
        shelf.point_and_click(title);
        let bar = shelf.area(title).unwrap();
        assert!(shelf.area(option).unwrap().top() >= bar.bottom(), "{title}");
        shelf.strike("escape");
        assert!(!shelf.has(option), "{option}");
    }
    shelf.strike("x");
    assert_eq!(shelf.written(), "xtext");
    finish(&mut shelf);
}

#[gpui::test]
fn a_chosen_option_runs_and_the_text_has_the_keyboard_again(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.choose_in_submenu("menu-View", "option-view.statusBar.toggle");
    assert!(!shelf.is_turned_on(Switch::StatusBar));
    assert!(!shelf.has("option-view.statusBar.toggle"));
    shelf.strike("x");
    assert_eq!(shelf.written(), "xtext");
    shelf.point_and_click("menu-Edit");
    shelf.strike("down enter");
    assert_eq!(shelf.written(), "text");
    finish(&mut shelf);
}

#[gpui::test]
fn an_option_that_can_not_run_does_nothing(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.point_and_click("menu-Edit");
    shelf.point_and_click("option-editor.undo");
    assert!(shelf.has("option-editor.undo"));
    shelf.strike("escape");
    finish(&mut shelf);
}

#[gpui::test]
fn the_arrows_and_the_mouse_move_between_menus(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.strike("f10");
    assert!(shelf.has("option-app.quit"));
    shelf.strike("right");
    assert!(!shelf.has("option-app.quit"));
    assert!(shelf.has("option-workspace.newChapter"));
    shelf.strike("left left");
    assert!(shelf.has("option-app.website"));
    let view = shelf.area("menu-View").unwrap().center();
    shelf.cx.simulate_mouse_move(view, None, Modifiers::none());
    assert!(shelf.has("option-view.distractionFree.toggle"));
    shelf.strike("escape");
    finish(&mut shelf);
}

#[gpui::test]
fn a_submenu_opens_and_its_options_run(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.cx.simulate_resize(size(px(1200.0), px(700.0)));
    shelf.strike("ctrl-a");
    shelf.point_and_click("menu-Format");
    for _ in 0..40 {
        if shelf.has("option-editor.format.strikethrough") {
            break;
        }
        shelf.strike("down");
    }
    shelf.strike("right");
    assert!(shelf.has("option-editor.format.strikethrough"));
    shelf.strike("enter");
    assert!(!shelf.has("option-editor.format.bold"));
    let is_struck = shelf.cx.read(|cx| {
        let chapter = shelf.project.read(cx).current().unwrap().read(cx);
        let look = chapter.view().read(cx).page().look();
        look.contains(odist_core::Look::STRIKETHROUGH)
    });
    assert!(is_struck);
    finish(&mut shelf);
}

#[gpui::test]
fn a_press_outside_and_on_the_title_close_a_menu(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.point_and_click("menu-Insert");
    let window = shelf.cx.update(|window, _| window.viewport_size());
    let outside = point(window.width - px(60.0), window.height / 2.0);
    shelf.cx.simulate_click(outside, Modifiers::none());
    assert!(!shelf.has("option-editor.footnote.insert"));
    shelf.point_and_click("menu-Insert");
    assert!(shelf.has("option-editor.footnote.insert"));
    let title = shelf.area("menu-Insert").unwrap().center();
    shelf
        .cx
        .simulate_mouse_down(title, MouseButton::Left, Modifiers::none());
    shelf
        .cx
        .simulate_mouse_up(title, MouseButton::Left, Modifiers::none());
    assert!(!shelf.has("option-editor.footnote.insert"));
    finish(&mut shelf);
}

#[gpui::test]
fn a_menu_taller_than_the_window_scrolls_to_the_row_chosen_with_the_keyboard(
    cx: &mut TestAppContext,
) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.cx.simulate_resize(size(px(1024.0), px(240.0)));
    shelf.point_and_click("menu-File");
    let last = "option-document.checkpoint";
    let bottom = px(240.0);
    assert!(shelf.area(last).is_none_or(|row| row.bottom() > bottom));
    shelf.strike("up");
    assert!(shelf.area(last).unwrap().bottom() <= bottom);
    shelf.strike("escape");
    finish(&mut shelf);
}

#[gpui::test]
fn the_menu_bar_is_hidden_and_shown_by_command(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    assert!(shelf.has("menu-File"));
    shelf.command("view.menuBar.toggle");
    assert!(!shelf.has("menu-File"));
    assert!(!shelf.is_turned_on(Switch::MenuBar));
    assert!(shelf.has("window-title"));
    shelf.strike("f10");
    assert!(!shelf.has("option-app.quit"));
    shelf.point_and_click("menu-Odist");
    assert!(shelf.has("option-app.quit"));
    shelf.strike("right");
    assert!(shelf.has("option-app.quit"));
    shelf.strike("escape");
    shelf.command("view.menuBar.toggle");
    assert!(shelf.has("menu-File"));
    finish(&mut shelf);
}

#[gpui::test]
fn the_menu_of_odist_fits_beside_the_others_in_every_window(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    let mut widths = Vec::new();
    for width in [640.0, 819.0, 820.0, 1400.0] {
        shelf.cx.simulate_resize(size(px(width), px(900.0)));
        let own = shelf.area("menu-Odist").unwrap();
        assert!(own.right() <= shelf.area("menu-File").unwrap().left());
        widths.push(own.size.width);
    }
    assert!(widths[0] == widths[1] && widths[2] == widths[3]);
    assert!(widths[0] < px(24.0) && widths[2] > px(40.0));
    finish(&mut shelf);
}

#[gpui::test]
fn breaks_are_inserted_and_removed_from_the_toolbar_and_the_menu(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.cx.simulate_resize(size(px(1900.0), px(900.0)));
    shelf.strike("right right");
    shelf.point_and_click("tool-editor.break.page");
    assert_eq!(shelf.written(), "te\nxt");
    let second_break = |shelf: &mut Shelf| {
        shelf.cx.read(|cx| {
            let chapter = shelf.project.read(cx).current().unwrap().read(cx);
            let document = chapter.view().read(cx).page().document();
            document.block_at(1).unwrap().own_break()
        })
    };
    assert_eq!(second_break(&mut shelf), Some(ParagraphBreak::Page));
    shelf.choose_in_submenu("menu-Insert", "option-editor.break.remove");
    assert_eq!(second_break(&mut shelf), None);
    finish(&mut shelf);
}
