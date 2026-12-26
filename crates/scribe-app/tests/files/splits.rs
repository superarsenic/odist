use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use crate::vim::in_vim;
use gpui::{Bounds, Modifiers, MouseButton, Pixels, TestAppContext, point, px, size};
use scribe_app::editor::EditorView;
use scribe_app::files::SplitCommand;
use scribe_workspace::{PaneId, Resize, SplitDirection};

impl Shelf {
    fn panes(&mut self) -> Vec<(PaneId, String, bool)> {
        self.cx.run_until_parked();
        self.cx.read(|cx| {
            let panes = self.project.read(cx).panes().all().into_iter();
            panes
                .map(|pane| {
                    let title = pane.chapter.map_or("", |chapter| chapter.title());
                    (pane.id, title.to_owned(), pane.is_active)
                })
                .collect()
        })
    }

    fn titles(&mut self) -> Vec<String> {
        self.panes()
            .into_iter()
            .map(|(_, title, _)| title)
            .collect()
    }

    fn active_split(&mut self) -> usize {
        let panes = self.panes();
        panes
            .iter()
            .position(|(_, _, is_active)| *is_active)
            .unwrap()
    }

    fn in_split<R>(&mut self, place: usize, read: impl FnOnce(&EditorView) -> R) -> R {
        let pane = self.panes()[place].0;
        self.cx.read(|cx| {
            let view = self.project.read(cx).view_in(pane, cx).unwrap();
            read(view.read(cx))
        })
    }

    fn caret_in(&mut self, place: usize) -> (usize, u32) {
        self.in_split(place, |view| {
            let caret = view.page().selection().caret;
            let index = view.page().document().block_index(caret.node);
            (index.unwrap(), caret.offset.0)
        })
    }

    pub fn caret_height_in(&mut self, place: usize) -> f32 {
        let pane = self.panes()[place].0;
        let project = self.project.clone();
        self.cx.update(|_, cx| {
            let view = project.read(cx).view_in(pane, cx).unwrap();
            view.update(cx, |view, cx| {
                view.step(cx, |page| {
                    let caret = page.selection().caret;
                    page.layout_mut().caret_rectangle(caret).unwrap().y
                })
            })
        })
    }

    pub fn drag(&mut self, from: gpui::Point<Pixels>, by: gpui::Point<Pixels>) {
        let none = Modifiers::none();
        self.cx.simulate_mouse_down(from, MouseButton::Left, none);
        self.cx.run_until_parked();
        for step in 1..=5 {
            let place = from + by * (step as f32 / 5.0);
            self.cx.simulate_mouse_move(place, MouseButton::Left, none);
        }
        self.cx
            .simulate_mouse_up(from + by, MouseButton::Left, none);
        self.cx.run_until_parked();
    }

    fn widths(&mut self) -> [Pixels; 2] {
        ["split-0", "split-1"].map(|name| self.area(name).unwrap().size.width)
    }
}

fn with_two_lines(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    let mut shelf = in_a_chapter(folder, cx);
    shelf.cx.simulate_resize(size(px(1400.0), px(900.0)));
    shelf.strike("ctrl-a backspace");
    shelf.cx.simulate_input("one");
    shelf.strike("enter");
    shelf.cx.simulate_input("two");
    shelf
}

fn is_inside(inner: Bounds<Pixels>, outer: Bounds<Pixels>) -> bool {
    inner.left() >= outer.left()
        && inner.right() <= outer.right()
        && inner.top() >= outer.top()
        && inner.bottom() <= outer.bottom()
}

#[gpui::test]
fn a_chapter_shown_twice_has_a_cursor_in_each_view(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_two_lines(&folder, cx);
    shelf.strike("ctrl-alt-right");
    assert_eq!(shelf.titles(), ["One", "One"]);
    assert_eq!(shelf.active_split(), 1);
    let left = shelf.area("split-0").unwrap();
    assert!(left.right() <= shelf.area("split-1").unwrap().left());
    assert_eq!(shelf.caret_in(1), (1, 3));
    shelf.strike("ctrl-home");
    assert_eq!(shelf.caret_in(0), (1, 3));
    shelf.cx.simulate_input("new");
    shelf.strike("enter");
    assert_eq!(shelf.caret_in(0), (2, 3));
    assert_eq!(shelf.caret_in(1), (1, 0));
    let text = |view: &EditorView| view.page().document().plain_text();
    assert_eq!(shelf.in_split(0, text), shelf.in_split(1, text));

    shelf.cx.simulate_click(left.center(), Modifiers::none());
    assert_eq!(shelf.active_split(), 0);
    assert_eq!(shelf.caret_in(1), (1, 0));
    shelf.cx.simulate_input("!");
    assert!(shelf.in_split(1, text).contains("two!"));
    finish(&mut shelf);
}

#[gpui::test]
fn going_back_to_a_split_goes_on_where_its_cursor_was(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_two_lines(&folder, cx);
    shelf.strike("ctrl-alt-down ctrl-home f6");
    shelf.cx.simulate_input("!");
    assert_eq!(shelf.block(1), "two!");
    shelf.strike("shift-f6");
    shelf.cx.simulate_input("?");
    assert_eq!(shelf.block(0), "?one");
    finish(&mut shelf);
}

#[gpui::test]
fn all_views_of_a_chapter_undo_the_same_changes(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_two_lines(&folder, cx);
    shelf.strike("ctrl-alt-right");
    shelf.cx.simulate_input("!");
    shelf.strike("f6 ctrl-home");
    shelf.cx.simulate_input("?");
    assert_eq!(shelf.block(0), "?one");
    shelf.strike("f6 ctrl-z");
    assert_eq!(shelf.block(0), "one");
    assert_eq!(shelf.block(1), "two!");
    shelf.strike("ctrl-z");
    assert_eq!(shelf.block(1), "two");
    shelf.strike("f6 ctrl-y ctrl-y");
    assert_eq!(shelf.block(0), "?one");
    assert_eq!(shelf.block(1), "two!");
    shelf.wait_until_saved();
    finish(&mut shelf);
}

#[gpui::test]
fn a_cursor_returns_with_the_text_that_another_view_deleted(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_two_lines(&folder, cx);
    shelf.strike("left ctrl-alt-right ctrl-a backspace");
    assert_eq!(shelf.written().trim_end(), "");
    shelf.strike("ctrl-z");
    assert_eq!(shelf.caret_in(0), (1, 2));
    finish(&mut shelf);
}

#[gpui::test]
fn text_stays_in_place_while_another_view_writes_above_it(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_two_lines(&folder, cx);
    for _ in 0..70 {
        shelf.strike("enter");
        shelf.cx.simulate_input("line");
    }
    shelf.strike("ctrl-alt-right");
    let before = shelf.caret_height_in(0);
    assert!(before > 0.0 && before < 800.0, "{before}");
    assert!(shelf.caret_height_in(1) > 0.0);
    shelf.strike("ctrl-home enter enter enter");
    let after = shelf.caret_height_in(0);
    assert!((after - before).abs() < 0.5, "{before} {after}");
    finish(&mut shelf);
}

#[gpui::test]
fn vim_works_in_the_split_that_is_used(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_vim(&folder, cx);
    shelf.feed("ione");
    shelf.strike("enter");
    shelf.feed("two");
    shelf.strike("escape ctrl-w");
    shelf.feed("v");
    assert_eq!(shelf.panes().len(), 2);
    shelf.feed("ggx");
    assert_eq!(shelf.block(0), "ne");
    shelf.strike("ctrl-w");
    shelf.feed("h");
    assert_eq!(shelf.active_split(), 0);
    shelf.feed("x");
    assert_eq!(shelf.block(1), "tw");
    shelf.feed(":q\n");
    assert_eq!(shelf.panes().len(), 1);
    shelf.feed("x");
    assert_eq!(shelf.block(0), "e");
    finish(&mut shelf);
}

#[gpui::test]
fn leaving_a_split_with_text_selected_goes_back_to_normal_mode(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_vim(&folder, cx);
    shelf.feed("ione two");
    shelf.strike("escape");
    shelf.feed("0");
    shelf.strike("ctrl-alt-right");
    shelf.feed("ve");
    assert!(!shelf.selection().is_empty());
    shelf.strike("ctrl-w");
    shelf.feed("h");
    shelf.feed("x");
    assert_eq!(shelf.block(0), "ne two");
    shelf.strike("ctrl-w");
    shelf.feed("l");
    assert!(shelf.selection().is_empty());
    shelf.feed("x");
    assert_eq!(shelf.block(0).chars().count(), 5);
    finish(&mut shelf);
}

#[gpui::test]
fn each_split_shows_its_own_chapter_until_it_is_closed(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("Two", "other");
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.strike("ctrl-alt-right");
    shelf.open("Two");
    assert_eq!(shelf.titles(), ["One", "Two"]);
    assert!(shelf.has("split-title-1"));
    shelf.point_and_click("split-title-0");
    shelf.wait_for_title(Some("One"));
    shelf.strike("f6");
    shelf.wait_for_title(Some("Two"));
    shelf.cx.simulate_input("an");
    assert_eq!(shelf.block(0), "another");
    shelf.strike("shift-f6 ctrl-w");
    shelf.wait_for_title(Some("Two"));
    let left = shelf.titles();
    assert!(left.iter().all(|title| title == "Two"), "{left:?}");
    finish(&mut shelf);
}

#[gpui::test]
fn splits_are_closed_with_the_button_and_by_command(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_two_lines(&folder, cx);
    assert!(!shelf.has("split-title-0"));
    shelf.strike("ctrl-alt-right ctrl-alt-down");
    assert_eq!(shelf.panes().len(), 3);
    shelf.point_and_click("close-split-0");
    assert_eq!(shelf.panes().len(), 2);
    assert_eq!(shelf.active_split(), 1);
    shelf.cx.simulate_input("!");
    assert_eq!(shelf.block(1), "two!");
    shelf.strike("ctrl-shift-w");
    assert_eq!(shelf.panes().len(), 1);
    assert!(!shelf.has("split-title-0"));
    shelf.cx.simulate_input("?");
    assert!(shelf.written().contains('?'));
    finish(&mut shelf);
}

#[gpui::test]
fn dragging_a_divider_changes_the_size_of_the_splits(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_two_lines(&folder, cx);
    shelf.strike("ctrl-alt-right");
    let [left, right] = shelf.widths();
    assert_eq!(left, right);
    let grip = shelf.area("divider-0").unwrap().center();
    shelf.drag(grip, point(px(-100.0), px(0.0)));
    let [left, right] = shelf.widths();
    assert!(
        (f32::from(right - left) - 200.0).abs() < 3.0,
        "{left} {right}"
    );
    let grip = shelf.area("divider-0").unwrap().center();
    shelf.cx.simulate_mouse_move(grip, None, Modifiers::none());
    shelf.cx.simulate_event(gpui::MouseDownEvent {
        button: MouseButton::Left,
        position: grip,
        modifiers: Modifiers::none(),
        click_count: 2,
        first_mouse: false,
    });
    let [left, right] = shelf.widths();
    assert_eq!(left, right);
    finish(&mut shelf);
}

#[gpui::test]
fn panels_and_the_find_bar_leave_the_splits_their_room(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_two_lines(&folder, cx);
    shelf.strike("ctrl-shift-f ctrl-alt-right");
    let side = shelf.area("sidebar").unwrap();
    assert!(side.right() <= shelf.area("split-0").unwrap().left());
    assert_eq!(shelf.in_split(0, |view| view.covered().left), 0.0);
    shelf.strike("ctrl-f");
    let bar = shelf.area("find-bar").unwrap();
    assert!(is_inside(bar, shelf.area("split-1").unwrap()));
    shelf.strike("escape ctrl-shift-w");
    assert!(shelf.in_split(0, |view| view.covered().left) > 0.0);
    finish(&mut shelf);
}

#[gpui::test]
fn a_project_comes_back_with_its_splits(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("Two", "other");
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.strike("ctrl-alt-right");
    shelf.open("Two");
    shelf.act(|project, window, cx| {
        project.run_split(SplitCommand::Split(SplitDirection::Down), window, cx);
        project.move_divider(0, 0.3, cx);
        project.finish_moving_divider();
    });
    assert_eq!(shelf.titles(), ["One", "Two", "Two"]);
    folder_again(&mut shelf, &folder);
    shelf.wait_for_title(Some("Two"));
    assert_eq!(shelf.titles(), ["One", "Two", "Two"]);
    assert_eq!(shelf.active_split(), 2);
    shelf.wait_for("the other chapter is shown", |shelf| {
        let pane = shelf.panes()[0].0;
        shelf
            .cx
            .read(|cx| shelf.project.read(cx).view_in(pane, cx).is_some())
    });
    let share = shelf
        .cx
        .read(|cx| shelf.project.read(cx).panes().all()[0].area.width);
    assert!((share - 0.3).abs() < 1e-9);

    let renaming = |shelf: &mut Shelf| {
        let path = folder.chapter("One");
        let project = shelf.project.clone();
        let task = shelf.cx.update(|window, cx| {
            project.update(cx, |project, cx| project.rename(&path, "Uno", window, cx))
        });
        shelf.finish_task(task)
    };
    assert_eq!(renaming(&mut shelf), Ok(()));
    assert_eq!(shelf.titles(), ["Uno", "Two", "Two"]);
    shelf.leave_book(&folder);
    std::fs::remove_file(folder.chapter("Two")).unwrap();
    shelf.open_book(&folder);
    assert_eq!(shelf.titles(), ["Uno"]);
    finish(&mut shelf);
}

impl Shelf {
    fn leave_book(&mut self, folder: &TestFolder) {
        let other = folder.0.join("empty");
        std::fs::create_dir_all(&other).unwrap();
        self.start_opening(other);
        self.wait_for("the other folder is open", |shelf| {
            let other = scribe_store::resolved_path(&folder.0.join("empty")).unwrap();
            shelf.is_in(&other)
        });
    }
}

fn folder_again(shelf: &mut Shelf, folder: &TestFolder) {
    shelf.leave_book(folder);
    shelf.open_book(folder);
}

#[gpui::test]
fn the_split_in_use_changes_its_size_from_the_keyboard(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_vim(&folder, cx);
    shelf.cx.simulate_resize(size(px(1400.0), px(900.0)));
    shelf.feed("ione");
    shelf.strike("escape");
    let can_run = |shelf: &mut Shelf, resize| {
        let command = SplitCommand::Resize(resize);
        let project = shelf.project.clone();
        shelf.cx.read(|cx| project.read(cx).can_run_split(command))
    };
    assert!(!can_run(&mut shelf, Resize::Wider));
    shelf.strike("ctrl-alt-right");
    assert!(can_run(&mut shelf, Resize::Wider) && !can_run(&mut shelf, Resize::Taller));
    let [left, right] = shelf.widths();
    for _ in 0..2 {
        shelf.strike("ctrl-w");
        shelf.feed(">");
    }
    let [narrower, wider] = shelf.widths();
    assert!(narrower < left && wider > right, "{narrower} {wider}");
    shelf.strike("ctrl-w");
    shelf.feed("<");
    let [_, less] = shelf.widths();
    assert!(less < wider && less > right);
    shelf.feed("x");
    assert_eq!(shelf.block(0), "on");
    finish(&mut shelf);
}
