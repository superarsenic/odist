use crate::menus::finish;
use crate::shelf::{Shelf, TestFolder, text_in};
use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext, point, px, size};
use odist_core::edit::heading_title;

fn in_a_project(folder: &TestFolder, chapters: &[&str], cx: &mut TestAppContext) -> Shelf {
    for name in chapters {
        std::fs::create_dir_all(folder.chapter(name).parent().unwrap()).unwrap();
        folder.write(name, name);
    }
    let mut shelf = Shelf::in_main_window(folder, cx);
    let first = folder.chapter(chapters[0]);
    shelf.act(|project, window, cx| project.open_file(first, window, cx));
    shelf.wait_for_title(Some(chapters[0]));
    shelf.cx.simulate_resize(size(px(1400.0), px(900.0)));
    shelf
}

fn write_sections(shelf: &mut Shelf) {
    shelf.strike("ctrl-a backspace");
    for (style, text) in [
        ("alt-1", "One"),
        ("alt-0", "first"),
        ("alt-2", "Sub"),
        ("alt-0", "second"),
        ("alt-1", "Two"),
        ("alt-0", "third"),
    ] {
        if text != "One" {
            shelf.strike("enter");
        }
        shelf.strike(style);
        shelf.cx.simulate_input(text);
    }
    shelf.cx.run_until_parked();
}

fn caret_text(shelf: &mut Shelf) -> (String, u32) {
    shelf.cx.run_until_parked();
    shelf.cx.read(|cx| {
        let chapter = shelf.project.read(cx).current().unwrap().read(cx);
        let page = chapter.view().read(cx).page();
        let caret = page.selection().caret;
        let node = page.document().node(caret.node).unwrap();
        (node.text().unwrap().as_str().to_owned(), caret.offset.0)
    })
}

fn press_mouse(shelf: &mut Shelf, name: &'static str, button: MouseButton, clicks: usize) {
    let position = shelf.area(name).unwrap().center();
    let modifiers = Modifiers::none();
    shelf.cx.simulate_mouse_move(position, None, modifiers);
    shelf.cx.simulate_event(MouseDownEvent {
        button,
        position,
        modifiers,
        click_count: clicks,
        first_mouse: false,
    });
    shelf.cx.simulate_event(MouseUpEvent {
        button,
        position,
        modifiers,
        click_count: clicks,
    });
    shelf.cx.run_until_parked();
}

#[gpui::test]
fn the_sidebar_lists_chapters_in_folders_and_opens_them(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_project(&folder, &["Doc", "notes/Ideas"], cx);
    assert!(!shelf.has("sidebar"));
    shelf.strike("f9");
    assert!(shelf.has("chapter-Doc"));
    assert!(!shelf.has("chapter-Ideas"));
    shelf.point_and_click("chapter-notes");
    shelf.point_and_click("chapter-Ideas");
    shelf.wait_for_title(Some("Ideas"));
    shelf.strike("ctrl-end");
    shelf.cx.simulate_input(" and more");
    assert_eq!(shelf.written().trim_end(), "notes/Ideas and more");
    shelf.point_and_click("chapter-notes");
    assert!(!shelf.has("chapter-Ideas"));
    shelf.strike("f9");
    assert!(!shelf.has("sidebar"));
    finish(&mut shelf);
}

#[gpui::test]
fn a_chapter_opened_by_shortcut_shows_in_its_closed_folder(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_project(&folder, &["Doc", "part/deep/Opening"], cx);
    shelf.strike("f9");
    assert!(!shelf.has("chapter-Opening"));
    shelf.strike("ctrl-1");
    shelf.wait_for_title(Some("Opening"));
    assert!(shelf.has("chapter-Opening"));
    finish(&mut shelf);
}

#[gpui::test]
fn the_list_of_chapters_works_with_the_keyboard(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_project(&folder, &["Doc", "part/Opening"], cx);
    shelf.strike("f9 ctrl-alt-o shift-tab");
    shelf.strike("home right");
    assert!(shelf.has("chapter-Opening"));
    shelf.strike("down left left");
    assert!(!shelf.has("chapter-Opening"));
    shelf.strike("right down enter");
    shelf.wait_for_title(Some("Opening"));
    shelf.cx.simulate_input("x");
    assert!(shelf.written().contains('x'));
    finish(&mut shelf);
}

#[gpui::test]
fn chapters_that_are_not_open_are_renamed_from_the_list(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_project(&folder, &["First", "Second"], cx);
    shelf.wait_for_title(Some("First"));
    shelf.strike("f9");
    press_mouse(&mut shelf, "chapter-Second", MouseButton::Right, 1);
    shelf.wait_for_title(Some("First"));
    shelf.point_and_click("option-workspace.renameChapter");
    shelf.cx.simulate_input("First");
    shelf.strike("enter");
    shelf.wait_for("an error", |shelf| shelf.has("error"));
    shelf.strike("ctrl-a");
    shelf.cx.simulate_input("Notes");
    shelf.strike("enter");
    shelf.wait_for("the new name", |shelf| shelf.has("chapter-Notes"));
    assert!(!shelf.has("chapter-Second"));
    shelf.wait_for_title(Some("First"));
    assert_eq!(text_in(&folder.chapter("Notes")), "Second");
    shelf.strike("f2");
    shelf.cx.simulate_input("Start");
    shelf.strike("enter");
    shelf.wait_for_title(Some("Start"));
    finish(&mut shelf);
}

#[gpui::test]
fn a_double_click_asks_for_the_name_of_a_chapter(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_project(&folder, &["First", "Second"], cx);
    shelf.wait_for_title(Some("First"));
    shelf.strike("f9");
    press_mouse(&mut shelf, "chapter-Second", MouseButton::Left, 2);
    shelf.cx.simulate_input("Notes");
    shelf.strike("enter");
    shelf.wait_for("the new name", |shelf| shelf.has("chapter-Notes"));
    finish(&mut shelf);
}

#[gpui::test]
fn the_outline_follows_the_headings_and_stands_alone_or_below_the_chapters(
    cx: &mut TestAppContext,
) {
    let folder = TestFolder::new();
    let mut shelf = in_a_project(&folder, &["Doc"], cx);
    shelf.strike("ctrl-alt-o");
    assert!(shelf.has("no-headings"));
    assert!(!shelf.has("chapters"));
    shelf.strike("escape");
    write_sections(&mut shelf);
    let sub = shelf.area("heading-Sub").unwrap();
    assert!(shelf.area("heading-One").unwrap().top() < sub.top());
    assert!(sub.top() < shelf.area("heading-Two").unwrap().top());
    shelf.strike("f9");
    let chapters = shelf.area("chapters").unwrap();
    assert!(chapters.bottom() <= shelf.area("outline").unwrap().top());
    shelf.point_and_click("heading-Sub");
    assert_eq!(caret_text(&mut shelf), ("Sub".into(), 0));
    shelf.strike("end");
    shelf.cx.simulate_input("way");
    assert!(shelf.has("heading-Subway"));
    finish(&mut shelf);
}

#[gpui::test]
fn the_outline_is_used_from_the_keyboard(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_project(&folder, &["Doc"], cx);
    write_sections(&mut shelf);
    shelf.strike("ctrl-alt-o up enter");
    assert_eq!(caret_text(&mut shelf), ("Sub".into(), 0));
    shelf.strike("ctrl-alt-o k enter");
    assert_eq!(caret_text(&mut shelf), ("One".into(), 0));
    shelf.strike("ctrl-alt-o shift-g enter");
    assert_eq!(caret_text(&mut shelf), ("Two".into(), 0));
    shelf.strike("ctrl-alt-o home escape");
    shelf.cx.simulate_input("x");
    assert_eq!(caret_text(&mut shelf), ("xTwo".into(), 1));
    finish(&mut shelf);
}

impl Shelf {
    fn titles_in_outline(&mut self) -> Vec<String> {
        self.view(|view, _, _| {
            let page = view.page();
            let sections = page.outline().sections().iter();
            let headings = sections.filter_map(|section| page.document().node(section.heading));
            headings.map(|heading| heading_title(heading)).collect()
        })
    }
}

#[gpui::test]
fn sections_are_moved_in_the_outline(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_project(&folder, &["Doc"], cx);
    write_sections(&mut shelf);
    shelf.strike("ctrl-alt-o up k alt-shift-down");
    assert_eq!(shelf.titles_in_outline(), ["Two", "One", "Sub"]);
    shelf.strike("enter");
    assert_eq!(caret_text(&mut shelf), ("One".into(), 0));
    shelf.strike("ctrl-z");
    assert_eq!(shelf.titles_in_outline(), ["One", "Sub", "Two"]);
    shelf.strike("ctrl-alt-o home shift-j");
    assert_eq!(shelf.titles_in_outline(), ["Two", "One", "Sub"]);
    shelf.strike("shift-k");
    assert_eq!(shelf.titles_in_outline(), ["One", "Sub", "Two"]);
    shelf.strike("escape");
    press_mouse(&mut shelf, "heading-Two", MouseButton::Right, 1);
    shelf.point_and_click("option-editor.section.moveUp");
    assert_eq!(shelf.titles_in_outline(), ["Two", "One", "Sub"]);
    shelf.strike("down enter");
    assert_eq!(caret_text(&mut shelf), ("One".into(), 0));
    finish(&mut shelf);
}

#[gpui::test]
fn the_section_at_the_cursor_moves_with_a_shortcut(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_project(&folder, &["Doc"], cx);
    write_sections(&mut shelf);
    shelf.strike("ctrl-alt-o up enter right alt-shift-down");
    assert_eq!(shelf.titles_in_outline(), ["One", "Two", "Sub"]);
    assert_eq!(caret_text(&mut shelf), ("Sub".into(), 1));
    shelf.strike("alt-shift-down");
    assert_eq!(shelf.titles_in_outline(), ["One", "Two", "Sub"]);
    shelf.strike("alt-shift-up");
    assert_eq!(shelf.titles_in_outline(), ["One", "Sub", "Two"]);
    assert_eq!(caret_text(&mut shelf), ("Sub".into(), 1));
    finish(&mut shelf);
}

#[gpui::test]
fn in_a_text_the_paragraph_moves_and_not_its_section(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_project(&folder, &["Doc"], cx);
    write_sections(&mut shelf);
    let lines = |shelf: &mut Shelf| shelf.written().lines().collect::<Vec<_>>().join(" ");
    assert_eq!(lines(&mut shelf), "One first Sub second Two third");
    shelf.strike("alt-shift-up");
    assert_eq!(lines(&mut shelf), "One first Sub second third Two");
    assert_eq!(caret_text(&mut shelf), ("third".into(), 5));
    shelf.strike("alt-shift-up shift-up alt-shift-up");
    assert_eq!(lines(&mut shelf), "One Sub third first second Two");
    shelf.strike("ctrl-z ctrl-z ctrl-z");
    assert_eq!(lines(&mut shelf), "One first Sub second Two third");
    shelf.strike("alt-shift-down");
    assert_eq!(lines(&mut shelf), "One first Sub second Two third");
    shelf.command("editor.section.moveUp");
    assert_eq!(shelf.titles_in_outline(), ["Two", "One", "Sub"]);
    finish(&mut shelf);
}

#[gpui::test]
fn vim_goes_back_from_a_heading_opened_in_the_outline(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_project(&folder, &["Doc"], cx);
    write_sections(&mut shelf);
    let before = caret_text(&mut shelf);
    shelf.strike("ctrl-alt-shift-v escape ctrl-alt-o home enter");
    assert_eq!(caret_text(&mut shelf).0, "One");
    shelf.strike("ctrl-o");
    assert_eq!(caret_text(&mut shelf).0, before.0);
    finish(&mut shelf);
}

#[gpui::test]
fn the_sidebar_covers_the_page_and_makes_room_beside_the_settings(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_project(&folder, &["Doc"], cx);
    let covered = |shelf: &mut Shelf| {
        shelf.cx.run_until_parked();
        shelf.cx.read(|cx| {
            let chapter = shelf.project.read(cx).current().unwrap().read(cx);
            chapter.view().read(cx).covered()
        })
    };
    shelf.strike("f9");
    let alone = shelf.area("sidebar").unwrap().size.width;
    assert_eq!(px(covered(&mut shelf).left), alone);
    shelf.strike("shift-f9");
    assert_eq!(shelf.area("settings").unwrap().size.width, alone);
    assert_eq!(shelf.area("sidebar").unwrap().size.width, alone);
    shelf.cx.simulate_resize(size(px(800.0), px(900.0)));
    let narrow = shelf.area("sidebar").unwrap().size.width;
    assert!(narrow < alone);
    assert_eq!(px(covered(&mut shelf).left), narrow);
    shelf.strike("f9");
    assert_eq!(covered(&mut shelf).left, 0.0);
    finish(&mut shelf);
}

fn thrown_away(shelf: &Shelf) -> Vec<(String, String)> {
    shelf.trash.thrown_away.lock().unwrap().clone()
}

#[gpui::test]
fn the_current_chapter_is_deleted_after_asking(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_project(&folder, &["Keep", "Doomed"], cx);
    shelf.strike("ctrl-1");
    shelf.wait_for_title(Some("Doomed"));
    shelf.strike("ctrl-end");
    shelf.cx.simulate_input(" newest words");
    shelf.strike("ctrl-shift-delete escape");
    assert!(folder.chapter("Doomed").exists());
    shelf.cx.simulate_input("!");
    shelf.press("ctrl-shift-delete enter");
    shelf.wait_for_title(Some("Keep"));
    shelf.wait_for("the file is gone", |_| !folder.chapter("Doomed").exists());
    let expected = ("Doomed.odist".to_owned(), "Doomed newest words!".to_owned());
    assert_eq!(thrown_away(&shelf), [expected]);
    shelf.press("ctrl-shift-delete enter");
    shelf.wait_for_title(None);
    finish(&mut shelf);
}

#[gpui::test]
fn chapters_are_deleted_from_the_list_with_the_mouse_and_the_keyboard(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_project(&folder, &["Keep", "One", "Two"], cx);
    shelf.strike("f9");
    shelf.point_and_click("delete-One");
    shelf.press("enter");
    shelf.wait_for("the row is gone", |shelf| !shelf.has("chapter-One"));
    press_mouse(&mut shelf, "chapter-Two", MouseButton::Right, 1);
    shelf.point_and_click("option-workspace.deleteChapter");
    shelf.strike("escape");
    shelf.strike("ctrl-alt-o shift-tab end delete");
    shelf.press("enter");
    shelf.wait_for("the row is gone", |shelf| !shelf.has("chapter-Two"));
    shelf.wait_for_title(Some("Keep"));
    assert!(folder.chapter("Keep").exists());
    let names: Vec<String> = thrown_away(&shelf)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(names, ["One.odist", "Two.odist"]);
    finish(&mut shelf);
}

#[gpui::test]
fn a_chapter_stays_when_the_trash_refuses_it(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_project(&folder, &["Keep", "Other"], cx);
    shelf
        .trash
        .is_full
        .store(true, std::sync::atomic::Ordering::Relaxed);
    shelf.strike("f9");
    shelf.point_and_click("delete-Other");
    shelf.press("enter");
    let problem = shelf.wait_for_problem();
    assert_eq!(problem.text, "The trash is full.");
    assert_eq!(text_in(&folder.chapter("Other")), "Other");
    finish(&mut shelf);
}

#[gpui::test]
fn a_chapter_whose_newest_text_cannot_be_saved_is_not_deleted(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_project(&folder, &["Keep"], cx);
    shelf.break_disk(odist_store::StoreError::DiskFull);
    shelf.cx.simulate_input("x");
    shelf.press("ctrl-shift-delete enter");
    let problem = shelf.wait_for_problem();
    assert!(problem.title.contains("not saved"), "{}", problem.title);
    assert!(folder.chapter("Keep").exists());
    assert!(thrown_away(&shelf).is_empty());
    assert!(shelf.written().contains('x'));
    shelf.repair_disk();
}

fn width_of(shelf: &mut Shelf, name: &'static str) -> f32 {
    shelf.area(name).unwrap().size.width.into()
}

fn pull(shelf: &mut Shelf, grip: &'static str, by: f32) {
    let from = shelf.area(grip).unwrap().center();
    shelf.drag(from, point(px(by), px(0.0)));
}

fn covered(shelf: &mut Shelf) -> (f32, f32) {
    shelf.cx.run_until_parked();
    shelf.cx.read(|cx| {
        let chapter = shelf.project.read(cx).current().unwrap().read(cx);
        let covered = chapter.view().read(cx).covered();
        (covered.left, covered.right)
    })
}

#[gpui::test]
fn the_edges_of_both_panels_can_be_dragged(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_project(&folder, &["Doc"], cx);
    shelf.cx.simulate_resize(size(px(1800.0), px(900.0)));
    assert!(!shelf.has("sidebar-grip") && !shelf.has("settings-grip"));
    shelf.strike("f9 shift-f9");
    pull(&mut shelf, "sidebar-grip", 60.0);
    pull(&mut shelf, "settings-grip", -100.0);
    assert_eq!(width_of(&mut shelf, "sidebar"), 440.0);
    assert_eq!(width_of(&mut shelf, "settings"), 480.0);
    assert_eq!(covered(&mut shelf), (440.0, 480.0));
    pull(&mut shelf, "sidebar-grip", -900.0);
    assert_eq!(width_of(&mut shelf, "sidebar"), 240.0);
    shelf.strike("f9 f9");
    assert_eq!(width_of(&mut shelf, "sidebar"), 240.0);
    let grip = shelf.area("settings-grip").unwrap().center();
    shelf.cx.simulate_event(MouseDownEvent {
        position: grip,
        button: MouseButton::Left,
        modifiers: Modifiers::none(),
        click_count: 2,
        first_mouse: false,
    });
    assert_eq!(width_of(&mut shelf, "settings"), 380.0);
    assert_eq!(width_of(&mut shelf, "sidebar"), 240.0);
    finish(&mut shelf);
}

#[gpui::test]
fn the_panels_change_their_width_by_command(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_project(&folder, &["Doc"], cx);
    shelf.cx.simulate_resize(size(px(1800.0), px(900.0)));
    shelf.strike("f9 shift-f9");
    shelf.command("view.sidebar.wider");
    shelf.command("view.sidebar.wider");
    shelf.command("view.pageSetup.narrower");
    assert_eq!(width_of(&mut shelf, "sidebar"), 420.0);
    assert_eq!(width_of(&mut shelf, "settings"), 360.0);
    assert_eq!(covered(&mut shelf), (420.0, 360.0));
    shelf.command("view.panels.resetWidths");
    assert_eq!(width_of(&mut shelf, "sidebar"), 380.0);
    assert_eq!(width_of(&mut shelf, "settings"), 380.0);
    finish(&mut shelf);
}

#[gpui::test]
fn the_preferences_stand_at_the_bottom_of_the_sidebar(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_project(&folder, &["Doc"], cx);
    shelf.strike("f9");
    let side = shelf.area("sidebar").unwrap();
    let button = shelf.area("tool-preferences").unwrap();
    assert!(side.bottom() - button.bottom() < px(10.0));
    assert!(shelf.area("chapters").unwrap().bottom() <= button.top());
    shelf.point_and_click("tool-preferences");
    assert!(shelf.has("preferences-dialog"));
    shelf.strike("escape");
    finish(&mut shelf);
}

#[gpui::test]
fn the_title_stands_in_the_middle_of_the_window(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_project(&folder, &["Doc"], cx);
    for width in [1200.0, 1600.0] {
        shelf.cx.simulate_resize(size(px(width), px(900.0)));
        let title = shelf.area("window-title").unwrap();
        assert!((f32::from(title.center().x) - width / 2.0).abs() < 1.0);
        assert!(title.left() > shelf.area("menu-Help").unwrap().right());
        assert!(!shelf.has("title-divider"));
    }
    finish(&mut shelf);
}

#[gpui::test]
fn a_title_without_room_in_the_middle_is_set_apart_from_the_menus(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let long = "A chapter with a rather long name";
    let mut shelf = in_a_project(&folder, &[long], cx);
    for width in [760.0, 800.0, 880.0] {
        shelf.cx.simulate_resize(size(px(width), px(900.0)));
        let menus = shelf.area("menu-Help").unwrap().right();
        let divider = shelf.area("title-divider").unwrap();
        let title = shelf.area("window-title").unwrap();
        let commands = shelf.area("commands").unwrap().left();
        assert!(divider.left() >= menus + px(8.0), "{width}");
        assert!(title.left() >= divider.right() + px(8.0), "{width}");
        assert!(title.right() <= commands, "{width}");
    }
    shelf.cx.simulate_resize(size(px(400.0), px(900.0)));
    assert!(!shelf.has("window-title"));
    finish(&mut shelf);
}

#[gpui::test]
fn a_chapter_is_duplicated_with_what_was_just_written(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_project(&folder, &["First", "Second"], cx);
    shelf.strike("f9");
    shelf.act(|project, window, cx| {
        let path = project.current().unwrap().read(cx).path().to_owned();
        project.duplicate_chapter(path, window, cx);
    });
    shelf.wait_for_title(Some("First copy"));
    shelf.strike("escape");
    shelf.cx.simulate_input("x");
    assert_eq!(shelf.written(), "xFirst");
    shelf.wait_until_saved();

    press_mouse(&mut shelf, "chapter-First copy", MouseButton::Right, 1);
    shelf.point_and_click("option-workspace.duplicateChapter");
    shelf.wait_for_title(Some("First copy copy"));
    assert_eq!(shelf.written(), "xFirst");
    shelf.strike("escape");

    press_mouse(&mut shelf, "chapter-Second", MouseButton::Right, 1);
    shelf.point_and_click("option-workspace.duplicateChapter");
    shelf.wait_for_title(Some("Second copy"));
    assert_eq!(shelf.written(), "Second");
    shelf.strike("escape");
    finish(&mut shelf);

    assert_eq!(text_in(&folder.chapter("First")), "First");
    assert_eq!(text_in(&folder.chapter("First copy")), "xFirst");
    let id_of = |name: &str| {
        let store = odist_store::DocumentStore::open(&folder.chapter(name)).unwrap();
        let id = store.document().id();
        store.close().unwrap();
        id
    };
    assert_ne!(id_of("First"), id_of("First copy"));
    assert_ne!(id_of("Second"), id_of("Second copy"));
}

impl Shelf {
    fn chapter_names(&mut self) -> Vec<String> {
        self.cx.run_until_parked();
        let project = self.project.clone();
        self.cx.read(|cx| {
            let chapters = project.read(cx).chapters().iter();
            chapters.map(|chapter| chapter.title().to_owned()).collect()
        })
    }

    fn drag_row(&mut self, from: &'static str, to: &'static str, height: f32) {
        self.hold(from, to, height);
        let area = self.area(to).unwrap();
        let end = point(
            area.left() + px(30.0),
            area.top() + area.size.height * height,
        );
        self.cx
            .simulate_mouse_up(end, MouseButton::Left, Modifiers::none());
        self.cx.run_until_parked();
    }

    fn hold(&mut self, from: &'static str, to: &'static str, height: f32) {
        let start = self.area(from).unwrap().center();
        let area = self.area(to).unwrap();
        let end = point(
            area.left() + px(30.0),
            area.top() + area.size.height * height,
        );
        let plain = Modifiers::none();
        self.cx.simulate_mouse_move(start, None, plain);
        self.cx.simulate_mouse_down(start, MouseButton::Left, plain);
        let held = Some(MouseButton::Left);
        self.cx
            .simulate_mouse_move(start + point(px(6.0), px(6.0)), held, plain);
        self.cx.simulate_mouse_move(end, held, plain);
        self.cx.simulate_mouse_move(end, held, plain);
        self.cx.run_until_parked();
    }
}

#[gpui::test]
fn chapters_are_dragged_to_a_place_that_stays(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_project(&folder, &["Alpha", "Beta", "Gamma"], cx);
    shelf.strike("f9");
    shelf.hold("chapter-Gamma", "chapter-Alpha", 0.2);
    assert!(shelf.has("drop-line"));
    assert!(shelf.has("chapter-in-hand"));
    let place = shelf.area("chapter-Alpha").unwrap();
    let end = point(
        place.left() + px(30.0),
        place.top() + place.size.height * 0.2,
    );
    shelf
        .cx
        .simulate_mouse_up(end, MouseButton::Left, Modifiers::none());
    assert_eq!(shelf.chapter_names(), ["Gamma", "Alpha", "Beta"]);
    assert!(!shelf.has("drop-line"));
    shelf.wait_for_title(Some("Alpha"));
    let gamma = shelf.area("chapter-Gamma").unwrap();
    assert!(gamma.top() < shelf.area("chapter-Alpha").unwrap().top());
    shelf.drag_row("chapter-Gamma", "chapter-Alpha", 0.8);
    assert_eq!(shelf.chapter_names(), ["Alpha", "Gamma", "Beta"]);
    shelf.drag_row("chapter-Gamma", "chapter-Alpha", 0.9);
    assert_eq!(shelf.chapter_names(), ["Alpha", "Gamma", "Beta"]);
    shelf.strike("ctrl-pagedown");
    shelf.wait_for_title(Some("Gamma"));
    shelf.command("workspace.newChapter");
    shelf.wait_for("the new chapter comes last", |shelf| {
        shelf.chapter_names().len() == 4 && shelf.chapter_names()[..3] == ["Alpha", "Gamma", "Beta"]
    });
    shelf.strike("escape");
    finish(&mut shelf);
    let mut shelf = Shelf::in_main_window(&folder, cx);
    let first = folder.chapter("Beta");
    shelf.act(|project, window, cx| project.open_file(first, window, cx));
    shelf.wait_for_title(Some("Beta"));
    assert_eq!(shelf.chapter_names()[..3], ["Alpha", "Gamma", "Beta"]);
    finish(&mut shelf);
}

#[gpui::test]
fn chapters_and_folders_move_by_command_and_keyboard(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_project(&folder, &["Beta", "part/One", "part/Two", "Zone"], cx);
    let before = shelf.chapter_names();
    shelf.strike("f9");
    let place = before.iter().position(|name| name == "Beta").unwrap();
    shelf.command("workspace.moveChapterDown");
    let after = shelf.chapter_names();
    assert_ne!(after, before);
    shelf.command("workspace.moveChapterUp");
    assert_eq!(shelf.chapter_names(), before);
    assert_eq!(before[place], "Beta");
    shelf.point_and_click("chapter-part");
    shelf.strike("shift-j shift-j shift-j");
    assert_eq!(shelf.chapter_names(), ["Beta", "Zone", "One", "Two"]);
    shelf.strike("shift-k shift-k");
    assert_eq!(shelf.chapter_names(), ["One", "Two", "Beta", "Zone"]);
    shelf.drag_row("chapter-Two", "chapter-One", 0.1);
    assert_eq!(shelf.chapter_names(), ["Two", "One", "Beta", "Zone"]);
    shelf.drag_row("chapter-Two", "chapter-Zone", 0.8);
    assert_eq!(shelf.chapter_names(), ["Two", "One", "Beta", "Zone"]);
    shelf.drag_row("chapter-Beta", "chapter-One", 0.8);
    assert_eq!(shelf.chapter_names(), ["Two", "One", "Beta", "Zone"]);
    shelf.drag_row("chapter-Zone", "chapter-One", 0.8);
    assert_eq!(shelf.chapter_names(), ["Two", "One", "Zone", "Beta"]);
    finish(&mut shelf);
}

#[gpui::test]
fn a_renamed_or_duplicated_chapter_keeps_its_place(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_project(&folder, &["Alpha", "Beta", "Gamma"], cx);
    shelf.strike("f9");
    shelf.drag_row("chapter-Gamma", "chapter-Alpha", 0.2);
    for (chapter, name) in [("chapter-Gamma", "Middle"), ("chapter-Alpha", "Zeta")] {
        press_mouse(&mut shelf, chapter, MouseButton::Right, 1);
        shelf.point_and_click("option-workspace.renameChapter");
        shelf.cx.simulate_input(name);
        shelf.strike("enter");
        shelf.wait_for("the new name", |shelf| {
            shelf.chapter_names().iter().any(|shown| shown == name)
        });
    }
    assert_eq!(shelf.chapter_names(), ["Middle", "Zeta", "Beta"]);
    press_mouse(&mut shelf, "chapter-Middle", MouseButton::Right, 1);
    shelf.point_and_click("option-workspace.duplicateChapter");
    shelf.wait_for("the copy stands below", |shelf| {
        shelf.chapter_names() == ["Middle", "Middle copy", "Zeta", "Beta"]
    });
    shelf.strike("escape");
    finish(&mut shelf);
}

#[gpui::test]
fn the_chapters_are_open_at_first_in_a_wide_window_and_the_choice_is_kept(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("Doc", "text");
    let mut shelf = Shelf::in_wide_main_window(&folder, cx);
    shelf.open_book(&folder);
    assert!(shelf.has("sidebar"));
    shelf.strike("f11 f11");
    assert!(shelf.has("sidebar"));
    shelf.strike("f9");
    assert!(!shelf.has("sidebar"));
    finish(&mut shelf);
    let mut again = Shelf::in_wide_main_window(&folder, cx);
    again.open_book(&folder);
    assert!(!again.has("sidebar"));
    again.strike("f9");
    finish(&mut again);
    let mut narrow = Shelf::in_main_window(&folder, cx);
    narrow.open_book(&folder);
    assert!(narrow.has("sidebar"));
    finish(&mut narrow);
}

#[gpui::test]
fn a_narrow_window_starts_without_the_chapters(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_project(&folder, &["Doc"], cx);
    assert!(!shelf.has("sidebar"));
    finish(&mut shelf);
}
