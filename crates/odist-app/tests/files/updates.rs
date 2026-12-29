use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder, text_in};
use crate::two_windows::with_a_second_project;
use gpui::{TestAppContext, px, size};
use odist_app::updates::{Progress, RELEASES_PAGE, Updates, use_updates};
use odist_store::StoreError;
use odist_update::{Offer, ReleaseFile, Restarted, UpdateError};
use odist_workspace::Switch;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const CHECK: &str = "app.checkForUpdates";
const FOUND: &str = "update-Update to 9.0.0";
const READY: &str = "update-Restart to update";
const FAILED: &str = "update-Update failed";
const CROSS: &str = "update-close";
const NOTICE: &str = "update-notice";
const UP_TO_DATE: Duration = Duration::from_secs(5);

#[derive(Default)]
struct Plan {
    is_newer: bool,
    is_changed: bool,
    cannot_start: bool,
    looks: usize,
    fetched: usize,
    restarts: Vec<(Option<PathBuf>, String)>,
}

#[derive(Clone, Default)]
struct TestUpdates(Arc<Mutex<Plan>>);

impl TestUpdates {
    fn with(change: impl FnOnce(&mut Plan), cx: &mut TestAppContext) -> Self {
        let updates = Self::default();
        change(&mut updates.0.lock().unwrap());
        cx.update(|cx| use_updates(updates.clone(), cx));
        updates
    }

    fn counts(&self) -> (usize, usize, usize) {
        let plan = self.0.lock().unwrap();
        (plan.looks, plan.fetched, plan.restarts.len())
    }
}

impl Updates for TestUpdates {
    fn look(&self) -> Result<Option<Offer>, UpdateError> {
        let mut plan = self.0.lock().unwrap();
        plan.looks += 1;
        let file = ReleaseFile {
            name: "odist".into(),
            size: 2_000_000,
            hash: [0; 32],
        };
        let offer = Offer::new("9.0.0".parse().unwrap(), file, String::new());
        Ok(plan.is_newer.then_some(offer))
    }

    fn fetch(&self, _: &Offer, progress: Progress) -> Result<(), UpdateError> {
        let mut plan = self.0.lock().unwrap();
        assert!(progress(1_000_000).is_continue());
        if plan.is_changed {
            return Err(UpdateError::Changed);
        }
        plan.fetched += 1;
        Ok(())
    }

    fn restart(&self, open: Option<&Path>) -> Result<Restarted, UpdateError> {
        let mut plan = self.0.lock().unwrap();
        let text = open.map(text_in).unwrap_or_default();
        plan.restarts.push((open.map(Path::to_owned), text));
        if plan.cannot_start {
            return Err(UpdateError::Unreadable);
        }
        Ok(Restarted::New)
    }

    fn confirm_start(&self) -> io::Result<()> {
        Ok(())
    }

    fn tidy(&self) -> io::Result<()> {
        Ok(())
    }
}

impl Shelf {
    fn press_enter(&mut self) {
        self.strike("enter");
        self.release("enter");
    }

    fn is_window_open(&mut self) -> bool {
        self.cx.run_until_parked();
        !self.cx.windows().is_empty()
    }
}

#[gpui::test]
fn an_update_saves_the_text_before_it_restarts(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let updates = TestUpdates::with(|plan| plan.is_newer = true, cx);
    let mut shelf = in_a_chapter(&folder, cx);
    let chapter = shelf.cx.read(|cx| {
        shelf
            .project
            .read(cx)
            .current()
            .unwrap()
            .read(cx)
            .path()
            .to_owned()
    });
    shelf.strike("x");
    shelf.point_and_click("menu-Odist");
    shelf.point_and_click("option-app.checkForUpdates");
    assert!(shelf.has(NOTICE));
    shelf.strike("y");
    assert_eq!(updates.counts(), (1, 0, 0));
    shelf.point_and_click(FOUND);
    shelf.wait_for("the download", |shelf| shelf.has(READY));
    shelf.strike("z");
    assert_eq!(updates.counts(), (1, 1, 0));
    shelf.point_and_click(READY);
    shelf.wait_for("the restart", |_| updates.counts().2 == 1);
    let restarts = updates.0.lock().unwrap().restarts.clone();
    assert_eq!(restarts, [(Some(chapter), "xyztext".to_owned())]);
    assert!(!shelf.is_window_open());
}

#[gpui::test]
fn an_update_closes_all_windows_before_it_restarts(cx: &mut TestAppContext) {
    let updates = TestUpdates::with(|plan| plan.is_newer = true, cx);
    let (mut shelf, _folder, _, _) = with_a_second_project(cx);
    shelf.command(CHECK);
    shelf.point_and_click(FOUND);
    shelf.wait_for("the download", |shelf| shelf.has(READY));
    shelf.point_and_click(READY);
    shelf.wait_for("the restart", |shelf| {
        shelf
            .cx
            .executor()
            .advance_clock(Duration::from_millis(100));
        updates.counts().2 == 1
    });
    assert!(!shelf.is_window_open());
}

#[gpui::test]
fn an_offer_can_wait(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let updates = TestUpdates::with(|plan| plan.is_newer = true, cx);
    let mut shelf = in_a_chapter(&folder, cx);
    for is_button in [false, true] {
        shelf.command(CHECK);
        assert!(shelf.has(FOUND));
        shelf.strike("x");
        shelf.command(CHECK);
        shelf.strike("z");
        if is_button {
            shelf.strike("tab");
            shelf.press_enter();
        } else {
            shelf.strike("escape");
        }
        assert!(!shelf.has(NOTICE));
        shelf.strike("y");
    }
    assert_eq!(shelf.written(), "xyxytext");
    assert_eq!(updates.counts(), (2, 0, 0));
    finish(&mut shelf);
    assert_eq!(updates.counts(), (2, 0, 0));
}

#[gpui::test]
fn the_newest_version_says_so(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let updates = TestUpdates::with(|_| {}, cx);
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.command(CHECK);
    shelf.cx.run_until_parked();
    assert!(shelf.has("update-Odist is up to date") && shelf.is_text_focused());
    shelf.command(CHECK);
    assert_eq!(updates.counts().0, 2);
    shelf.cx.executor().advance_clock(UP_TO_DATE);
    shelf.cx.run_until_parked();
    assert!(!shelf.has(NOTICE) && shelf.is_text_focused());
    finish(&mut shelf);
}

#[gpui::test]
fn a_changed_download_is_refused_and_the_page_is_offered(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let change = |plan: &mut Plan| (plan.is_newer, plan.is_changed) = (true, true);
    let updates = TestUpdates::with(change, cx);
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.command(CHECK);
    shelf.point_and_click(FOUND);
    shelf.wait_for("the refusal", |shelf| shelf.has(FAILED));
    assert!(
        shelf.has("message-The new version isn't as it was released, so it was not installed.")
    );
    shelf.point_and_click(FAILED);
    assert_eq!(shelf.cx.opened_url().as_deref(), Some(RELEASES_PAGE));
    shelf.command(CHECK);
    shelf.strike("escape");
    assert!(!shelf.has(NOTICE));
    assert_eq!(updates.counts(), (1, 0, 0));
    shelf.strike("x");
    assert_eq!(shelf.written(), "xtext");
    finish(&mut shelf);
}

#[gpui::test]
fn text_that_cannot_be_saved_stops_the_update(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let updates = TestUpdates::with(|plan| plan.is_newer = true, cx);
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.break_disk(StoreError::InUse);
    shelf.strike("x");
    shelf.command(CHECK);
    shelf.point_and_click(FOUND);
    shelf.wait_for("the download", |shelf| shelf.has(READY));
    shelf.point_and_click(READY);
    let problem = shelf.wait_for_problem();
    assert_eq!(updates.counts(), (1, 1, 0));
    let keep = problem
        .choices
        .iter()
        .find(|choice| choice.remedy == odist_app::files::Remedy::KeepOpen);
    shelf.point_and_click(keep.unwrap().label);
    shelf.repair_disk();
    shelf.strike("y");
    shelf.wait_until_saved();
    assert!(shelf.has(READY));
    finish(&mut shelf);
    assert_eq!(updates.counts(), (1, 1, 0));
}

#[gpui::test]
fn a_program_that_cannot_start_again_says_so(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let change = |plan: &mut Plan| (plan.is_newer, plan.cannot_start) = (true, true);
    let updates = TestUpdates::with(change, cx);
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.command(CHECK);
    shelf.point_and_click(FOUND);
    shelf.wait_for("the download", |shelf| shelf.has(READY));
    shelf.point_and_click(READY);
    shelf.wait_for("the restart", |_| updates.counts().2 == 1);
    assert!(shelf.has("not-started") && !shelf.has(NOTICE));
    assert!(shelf.has("Open the download page"));
    shelf.strike("escape");
    assert!(!shelf.is_window_open());
}

#[gpui::test]
fn odist_looks_by_itself_only_when_asked_to(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let updates = TestUpdates::with(|plan| plan.is_newer = true, cx);
    let mut shelf = in_a_chapter(&folder, cx);
    assert!(!shelf.is_turned_on(Switch::UpdateCheck));
    shelf.command("app.preferences");
    shelf.point_and_click("preferences-Start");
    shelf.point_and_click("preference-Look for a new version");
    assert!(shelf.is_turned_on(Switch::UpdateCheck));
    shelf.strike("escape");
    finish(&mut shelf);
    assert_eq!(updates.counts(), (0, 0, 0));

    let mut again = Shelf::in_main_window(&folder, cx);
    again.open_book(&folder);
    again.wait_for("the notice", |shelf| shelf.has(NOTICE));
    assert!(again.is_text_focused());
    again.point_and_click(CROSS);
    assert!(!again.has(NOTICE) && again.is_text_focused());
    assert_eq!(updates.counts(), (1, 0, 0));
    finish(&mut again);

    let mut last = Shelf::in_main_window(&folder, cx);
    last.open_book(&folder);
    last.wait_for("the notice", |shelf| shelf.has(NOTICE));
    assert_eq!(updates.counts(), (2, 0, 0));
    last.point_and_click(FOUND);
    last.wait_for("the download", |shelf| shelf.has(READY));
    last.point_and_click(READY);
    last.wait_for("the restart", |_| updates.counts().2 == 1);
    assert_eq!(updates.counts(), (2, 1, 1));
}

#[gpui::test]
fn a_program_without_updates_offers_the_page(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.command(CHECK);
    assert!(shelf.has("message-This copy of Odist can't update itself."));
    shelf.point_and_click(FAILED);
    assert_eq!(shelf.cx.opened_url().as_deref(), Some(RELEASES_PAGE));
    shelf.point_and_click(CROSS);
    assert!(!shelf.has(NOTICE) && shelf.is_text_focused());
    finish(&mut shelf);
}

#[gpui::test]
fn the_button_stands_in_the_title_bar_beside_the_commands(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    TestUpdates::with(|plan| plan.is_newer = true, cx);
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.command(CHECK);
    let mut widths = Vec::new();
    for width in [640.0, 720.0, 800.0, 1400.0] {
        shelf.cx.simulate_resize(size(px(width), px(900.0)));
        let notice = shelf.area(NOTICE).unwrap();
        let menus = shelf.area("menu-Tools").unwrap();
        let commands = shelf.area("commands").unwrap();
        assert!(notice.left() >= menus.right(), "{width}");
        assert!(notice.right() <= commands.left(), "{width}");
        assert!(commands.right() <= px(width), "{width}");
        assert!(notice.bottom() <= px(34.0), "{width}");
        widths.push(notice.size.width);
    }
    assert!(widths[0] < px(60.0) && widths[1] > px(100.0));
    finish(&mut shelf);
}

#[gpui::test]
fn without_a_title_bar_the_button_is_in_the_lower_left_corner(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    TestUpdates::with(|plan| plan.is_newer = true, cx);
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.cx.simulate_resize(size(px(1400.0), px(900.0)));
    shelf.command("view.distractionFree.toggle");
    shelf.command(CHECK);
    let notice = shelf.area(NOTICE).unwrap();
    assert!(notice.center().x < px(700.0) && notice.top() > px(720.0));
    shelf.command(CHECK);
    shelf.strike("escape");
    assert!(!shelf.has(NOTICE));
    shelf.command("view.distractionFree.toggle");
    finish(&mut shelf);
}

#[gpui::test]
fn a_downloaded_version_can_wait_and_come_back(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let updates = TestUpdates::with(|plan| plan.is_newer = true, cx);
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.command(CHECK);
    shelf.command(CHECK);
    shelf.press_enter();
    shelf.wait_for("the download", |shelf| shelf.has(READY));
    assert!(shelf.is_text_focused());
    shelf.command("palette.commands");
    shelf.strike("escape");
    assert_eq!(updates.counts(), (1, 1, 0));
    shelf.point_and_click(CROSS);
    assert!(!shelf.has(NOTICE) && shelf.is_text_focused());
    shelf.strike("x");
    shelf.command(CHECK);
    assert!(shelf.has(READY));
    assert_eq!(updates.counts(), (1, 1, 0));
    shelf.press_enter();
    shelf.wait_for("the restart", |_| updates.counts().2 == 1);
    assert_eq!(updates.0.lock().unwrap().restarts[0].1, "xtext");
    assert!(!shelf.is_window_open());
}
