#![allow(clippy::unwrap_used)]

use gpui::{AppContext, Focusable, TestAppContext, VisualTestContext, px, size};
use gpui_component::Root;
use scribe_app::start::prepare;
use scribe_app::trial::{Trial, sample_chapter};
use scribe_text::Typesetter;

#[gpui::test]
fn the_trial_starts_in_the_text_and_tab_leads_to_the_picker_and_back(cx: &mut TestAppContext) {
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
    assert!(!is_in_text(&mut cx));
    cx.simulate_keystrokes("shift-tab c");
    assert!(is_in_text(&mut cx));
    let text = cx.read(|cx| editor.read(cx).page().document().plain_text());
    assert!(text.starts_with("acThe Bridge of Salt\nLong ago"));
}
