use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::TestAppContext;
use sanat_app::platform::{BarChange, TitleBarKind};
use sanat_workspace::{ComputerSettings, Switch};

const OPTION: &str = "option-view.systemTitleBar.toggle";

fn switch_bar(shelf: &mut Shelf) {
    shelf.point_and_click("menu-View");
    shelf.point_and_click(OPTION);
}

#[gpui::test]
fn the_system_title_bar_takes_the_place_of_the_own_one(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    assert!(shelf.has("window-title"));
    switch_bar(&mut shelf);
    assert_eq!(shelf.title_bars.shown.get(), TitleBarKind::System);
    assert!(!shelf.has("window-title"));
    assert!(shelf.has("menu-File") && shelf.has("commands"));
    shelf.strike("ctrl-shift-m");
    assert!(!shelf.has("menu-File") && !shelf.has("commands"));
    shelf.strike("ctrl-shift-m");
    switch_bar(&mut shelf);
    assert_eq!(shelf.title_bars.shown.get(), TitleBarKind::Own);
    assert!(shelf.has("window-title"));
    assert!(!shelf.has("message-The title bar changes when Sanat starts the next time."));
    finish(&mut shelf);
}

#[gpui::test]
fn the_own_bar_stays_without_menus_because_it_closes_the_window(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.strike("ctrl-shift-m");
    assert!(!shelf.has("menu-File"));
    assert!(shelf.has("window-title"));
    finish(&mut shelf);
}

#[gpui::test]
fn a_bar_that_changes_later_is_kept_until_then_and_told(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    let told = [
        (
            BarChange::AtTheNextStart,
            "message-The title bar changes when Sanat starts the next time.",
        ),
        (
            BarChange::NotOffered,
            "message-This desktop does not let Sanat change the title bar.",
        ),
    ];
    for (change, message) in told {
        shelf.title_bars.change.set(change);
        switch_bar(&mut shelf);
        assert!(shelf.is_turned_on(Switch::SystemTitleBar));
        assert!(shelf.has("window-title"));
        assert!(shelf.has(message), "{change:?}");
        switch_bar(&mut shelf);
        assert!(!shelf.is_turned_on(Switch::SystemTitleBar));
    }
    switch_bar(&mut shelf);
    finish(&mut shelf);
    let (data, work) = (folder.0.join("data"), folder.0.join("data/work"));
    assert!(ComputerSettings::was_on(
        &data,
        &work,
        Switch::SystemTitleBar
    ));
}
