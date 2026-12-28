use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::{TestAppContext, px, size};
use odist_app::licences::{Licences, use_licences};

const DIALOG: &str = "about-dialog";

fn some_licences() -> Licences {
    let long: Vec<String> = (0..500).map(|line| format!("Line {line}")).collect();
    let part = |name: &str, licence: &str, text: usize| {
        format!(r#"{{"name":"{name}","version":"1.0","licence":"{licence}","texts":[{text}]}}"#)
    };
    let parts = [
        part("anchor", "MIT", 0),
        part("rope", "Apache-2.0", 1),
        part("sail", "MIT", 0),
    ];
    let (parts, long) = (parts.join(","), long.join("\\n"));
    let json = format!(r#"{{"parts":[{parts}],"texts":["short","{long}"]}}"#);
    Licences::from_json(&json).unwrap()
}

fn with_about(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    let mut shelf = in_a_chapter(folder, cx);
    shelf.cx.simulate_resize(size(px(1100.0), px(750.0)));
    shelf.point_and_click("menu-Tools");
    shelf.point_and_click("option-app.about");
    assert!(shelf.has(DIALOG));
    shelf
}

#[gpui::test]
fn a_click_on_the_icon_shows_it_and_escape_leads_back_to_the_text(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.point_and_click("app-icon");
    assert!(shelf.has(DIALOG));
    shelf.strike("escape");
    assert!(!shelf.has(DIALOG));
    shelf.strike("x");
    assert_eq!(shelf.written(), "xtext");
    finish(&mut shelf);
}

#[gpui::test]
fn every_part_and_its_whole_licence_can_be_read_by_keyboard(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    cx.update(|cx| use_licences(some_licences(), cx));
    let mut shelf = with_about(&folder, cx);
    assert!(shelf.has("part-2"));
    assert!(shelf.has("licence-line-0"));
    assert!(!shelf.has("licence-line-1"));
    shelf.strike("down");
    assert!(shelf.has("licence-line-1"));
    shelf.strike("pagedown pagedown pagedown");
    assert!(!shelf.has("licence-line-0"));
    assert!(shelf.has("licence-line-70"));
    shelf.strike("pageup pageup pageup");
    assert!(shelf.has("licence-line-0"));
    shelf.strike("escape");
    assert!(!shelf.has(DIALOG));
    shelf.strike("x");
    assert_eq!(shelf.written(), "xtext");
    finish(&mut shelf);
}

#[gpui::test]
fn the_parts_are_searched_and_chosen_with_the_mouse(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    cx.update(|cx| use_licences(some_licences(), cx));
    let mut shelf = with_about(&folder, cx);
    shelf.point_and_click("part-1");
    assert!(shelf.has("licence-line-1"));
    shelf.strike("m i t");
    assert!(shelf.has("part-1"));
    assert!(!shelf.has("part-2"));
    assert!(!shelf.has("licence-line-1"));
    shelf.strike("x");
    assert!(!shelf.has("part-0"));
    assert!(!shelf.has("licence-line-0"));
    shelf.strike("escape");
    finish(&mut shelf);
}

#[gpui::test]
fn the_window_fits_into_a_small_one_and_closes_without_any_texts(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    cx.update(|cx| use_licences(some_licences(), cx));
    let mut shelf = with_about(&folder, cx);
    shelf.cx.simulate_resize(size(px(500.0), px(400.0)));
    shelf.cx.run_until_parked();
    let area = shelf.area(DIALOG).unwrap();
    assert!(
        area.top() >= px(0.0) && area.bottom() <= px(400.0),
        "{area:?}"
    );
    assert!(
        area.left() >= px(0.0) && area.right() <= px(500.0),
        "{area:?}"
    );
    assert!(shelf.area("about-text").unwrap().size.width > px(100.0));
    shelf.strike("escape");
    shelf
        .cx
        .update(|_, cx| use_licences(Licences::default(), cx));
    shelf.cx.simulate_resize(size(px(1100.0), px(750.0)));
    shelf.point_and_click("menu-Tools");
    shelf.point_and_click("option-app.about");
    assert!(!shelf.has("about-text"));
    shelf.strike("enter");
    shelf.release("enter");
    assert!(!shelf.has(DIALOG));
    finish(&mut shelf);
}
