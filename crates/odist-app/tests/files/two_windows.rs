use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::{AnyWindowHandle, AppContext, TestAppContext, px, size};
use gpui_component::Root;
use odist_app::editor::{Aids, KnownTags, OfWindow, Zoom};
use odist_app::files::{OpenProjects, Project};
use odist_app::window::MainWindow;
use odist_workspace::{ProjectPath, Switch};
use std::path::{Path, PathBuf};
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

fn project_in(window: AnyWindowHandle, cx: &mut TestAppContext) -> Option<gpui::Entity<Project>> {
    let project = cx.update_window(window, |root, _, cx| {
        let root = root.downcast::<Root>().ok()?;
        let main = root.read(cx).view().clone().downcast::<MainWindow>().ok()?;
        Some(main.read(cx).project().clone())
    });
    project.ok().flatten()
}

fn shown_in(window: AnyWindowHandle, cx: &mut TestAppContext) -> Option<PathBuf> {
    let project = project_in(window, cx)?;
    cx.read(|cx| project.read(cx).folder().map(Path::to_owned))
}

fn open_in(shelf: &mut Shelf, folder: &Path) {
    let folder = folder.to_owned();
    shelf.act(|project, window, cx| project.open_folder(folder, window, cx));
}

pub fn with_a_second_project(
    cx: &mut TestAppContext,
) -> (Shelf, TestFolder, PathBuf, AnyWindowHandle) {
    cx.update(OpenProjects::begin);
    let folder = TestFolder::new();
    folder.write("One", "text");
    let second = folder.0.join("Second book");
    std::fs::create_dir(&second).unwrap();
    std::fs::copy(folder.chapter("One"), second.join("Two.odist")).unwrap();
    let mut shelf = Shelf::in_main_window(&folder, cx);
    shelf.open_book(&folder);
    let first = shelf.cx.windows()[0];
    open_in(&mut shelf, &second);
    let wanted = second.clone();
    shelf.wait_for("the second project has a window", |shelf| {
        let windows = shelf.cx.windows();
        let other = windows.into_iter().find(|window| *window != first);
        other.is_some_and(|other| shown_in(other, &mut shelf.cx).as_ref() == Some(&wanted))
    });
    let windows = shelf.cx.windows();
    let other = windows.into_iter().find(|window| *window != first);
    (shelf, folder, second, other.unwrap())
}

#[gpui::test]
fn a_second_project_gets_a_window_and_an_open_one_comes_to_the_front(cx: &mut TestAppContext) {
    let (mut shelf, folder, second, other) = with_a_second_project(cx);
    let first = shelf.cx.windows();
    let first = first.into_iter().find(|window| *window != other).unwrap();
    assert_eq!(
        shown_in(first, &mut shelf.cx).as_deref(),
        Some(folder.book().as_path())
    );

    shelf.cx.update(|window, _| window.activate_window());
    open_in(&mut shelf, &second);
    shelf.cx.run_until_parked();
    assert_eq!(shelf.cx.windows().len(), 2);
    assert_eq!(shelf.cx.update(|_, cx| cx.active_window()), Some(other));

    let file = folder.chapter("One");
    let project = project_in(other, &mut shelf.cx).unwrap();
    let opened = shelf.cx.update_window(other, |_, window, cx| {
        project.update(cx, |project, cx| project.open_file(file, window, cx));
    });
    opened.unwrap();
    shelf.cx.run_until_parked();
    assert_eq!(shelf.cx.windows().len(), 2);
    assert_eq!(shelf.cx.update(|_, cx| cx.active_window()), Some(first));
    let shown = shelf.cx.read(|cx| shelf.project.read(cx).current_place(cx));
    assert_eq!(shown, ProjectPath::new("One.odist"));

    shelf.command("app.quit");
    shelf.wait_for("both windows are closed", |shelf| {
        shelf.cx.windows().is_empty()
    });
}

#[gpui::test]
fn a_preference_changed_in_one_window_holds_in_the_other(cx: &mut TestAppContext) {
    let (mut shelf, _folder, _, other) = with_a_second_project(cx);
    let has_numbers = |shelf: &mut Shelf| {
        shelf.cx.run_until_parked();
        let aids = shelf.cx.update_window(other, |_, window, cx| {
            Aids::in_window(window.window_handle().window_id(), cx)
        });
        aids.unwrap().shows_numbers
    };
    let before = has_numbers(&mut shelf);
    shelf.command("view.lineNumbers.toggle");
    assert_eq!(has_numbers(&mut shelf), !before);
    assert_eq!(shelf.is_turned_on(Switch::LineNumbers), !before);

    let project = project_in(other, &mut shelf.cx).unwrap();
    let closing = shelf.cx.update_window(other, |_, window, cx| {
        project.update(cx, |project, cx| project.finish(window, cx));
    });
    closing.unwrap();
    shelf.wait_for("one window is left", |shelf| shelf.cx.windows().len() == 1);
    shelf.command("view.lineNumbers.toggle");
    assert_eq!(shelf.is_turned_on(Switch::LineNumbers), before);
    finish(&mut shelf);
}

#[gpui::test]
fn a_small_window_keeps_the_interface_small_only_while_it_is_open(cx: &mut TestAppContext) {
    let folders = [TestFolder::new(), TestFolder::new()];
    let mut large = in_a_chapter(&folders[0], cx);
    large.cx.simulate_resize(size(px(1600.0), px(1000.0)));
    large.command("view.interfaceSize.largest");
    let height = |shelf: &mut Shelf| {
        shelf.cx.run_until_parked();
        shelf.cx.debug_bounds("commands").unwrap().size.height
    };
    let enlarged = height(&mut large);
    let mut small = in_a_chapter(&folders[1], cx);
    small.cx.simulate_resize(size(px(640.0), px(400.0)));
    small.cx.run_until_parked();
    assert!(height(&mut large) < enlarged);
    finish(&mut small);
    assert_eq!(height(&mut large), enlarged);
    finish(&mut large);
}
