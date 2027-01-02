#![allow(clippy::unwrap_used)]

use gpui::{AppContext, Focusable, TestAppContext, VisualTestContext, px, size};
use gpui_component::Root;
use odist_app::editor::{EditorCommand, Notice, Page, Step};
use odist_app::start::{after_first_frame, prepare};
use odist_app::trial::{LAST_SENTENCE, Trial, sample_chapter};
use odist_core::{Id, PageSetup, Position, Selection};
use odist_layout::Movement;
use odist_text::Typesetter;
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

#[gpui::test]
fn tab_writes_in_the_trial_and_shift_tab_leads_to_the_picker_and_back(cx: &mut TestAppContext) {
    cx.update(prepare).unwrap();
    let mut shown = None;
    let window = cx.open_window(size(px(1100.0), px(700.0)), |window, cx| {
        let typesetter = Typesetter::with_bundled_fonts();
        let trial = cx.new(|cx| Trial::new(sample_chapter().unwrap(), typesetter, window, cx));
        shown = Some(trial.clone());
        Root::new(trial, window, cx)
    });
    let editor = cx.read(|cx| shown.unwrap().read(cx).editor().clone());
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.update(|window, _| window.activate_window());
    let is_in_text = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| editor.focus_handle(cx).is_focused(window))
    };
    assert!(is_in_text(&mut cx));
    cx.simulate_keystrokes("a tab b");
    assert!(is_in_text(&mut cx));
    cx.simulate_keystrokes("shift-tab");
    assert!(!is_in_text(&mut cx));
    cx.simulate_keystrokes("tab c");
    assert!(is_in_text(&mut cx));
    let text = cx.read(|cx| editor.read(cx).page().document().plain_text());
    assert!(text.starts_with("a\tbcThe Bridge of Salt\nLong ago"));
}

#[gpui::test]
fn a_notice_of_the_editor_is_shown_read_aloud_and_goes_away(cx: &mut TestAppContext) {
    cx.update(prepare).unwrap();
    let window = cx.open_window(size(px(1100.0), px(700.0)), |window, cx| {
        let typesetter = Typesetter::with_bundled_fonts();
        Trial::new(sample_chapter().unwrap(), typesetter, window, cx)
    });
    let trial = window.root(cx).unwrap();
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.simulate_accessibility_activation();
    let shown = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            window.debug_a11y_tree_json().unwrap()
        })
    };
    let text = &*Notice::TableTooLarge.text();
    assert!(!shown(&mut cx).contains(text));
    let editor = cx.read(|cx| trial.read(cx).editor().clone());
    editor.update(&mut cx, |_, cx| cx.emit(Notice::TableTooLarge));
    assert!(shown(&mut cx).contains(text));
    cx.executor().advance_clock(Duration::from_secs(11));
    assert!(!shown(&mut cx).contains(text));
}

fn trial_page() -> Page {
    let page = Page::new(sample_chapter().unwrap(), Typesetter::with_bundled_fonts());
    let mut page = page.on_paper(&PageSetup::default());
    page.fit(700.0, 2000.0);
    page
}

fn block(page: &Page, text: &str) -> Id {
    let mut blocks = page.document().blocks();
    let found = blocks.find(|node| node.text().unwrap().as_str() == text);
    found.unwrap().id
}

fn text_at_caret(page: &Page) -> String {
    let node = page.document().node(page.selection().caret.node).unwrap();
    node.text().unwrap().as_str().to_owned()
}

#[test]
fn the_table_crosses_a_page_and_the_chapter_is_longer_than_the_read_area() {
    let mut page = trial_page();
    let (first, last) = (block(&page, "Keeper"), block(&page, "Together"));
    let mut page_of = |id| page.layout_mut().page_of(Position::new(id, 0)).unwrap();
    assert_eq!(page_of(first) + 1, page_of(last));
    let document = page.document();
    assert!(document.block_count() > 400);
    let end = document.last_block().unwrap();
    assert_eq!(end.text().unwrap().as_str(), LAST_SENTENCE);
}

#[test]
fn up_and_down_walk_through_the_cells_of_a_column() {
    let mut page = trial_page();
    let start = block(&page, "Nights");
    page.select(Selection::at(Position::new(start, 1)));
    let mut below = Vec::new();
    while below.last().is_none_or(|text| text != "Together") {
        page.run(EditorCommand::Move(Step::Layout(Movement::Down)))
            .unwrap();
        below.push(text_at_caret(&page));
    }
    assert_eq!(below.len(), 21);
    assert_eq!(below[..3], ["12", "9", "4"]);
    page.run(EditorCommand::Move(Step::Layout(Movement::Up)))
        .unwrap();
    assert_eq!(text_at_caret(&page), "20");
}

#[test]
fn the_sum_follows_a_number_written_above_it() {
    let mut page = trial_page();
    let salt = block(&page, "30");
    page.select(Selection::at(Position::new(salt, 0)));
    page.write(None, "1").unwrap();
    block(&page, "625");
}

#[gpui::test]
fn work_after_the_first_frame_waits_for_it(cx: &mut TestAppContext) {
    cx.update(prepare).unwrap();
    let is_done = Rc::new(Cell::new(false));
    let done = is_done.clone();
    let window = cx.add_empty_window();
    window.update(|window, _| after_first_frame(window, move |_| done.set(true)));
    let mut next_frame = || window.update(|window, cx| window.simulate_next_frame(cx));
    next_frame();
    assert!(!is_done.get());
    next_frame();
    assert!(is_done.get());
}
