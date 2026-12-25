use super::word_count::WordCount;
use crate::files::{Chapter, SaveState};
use crate::theme::{SMALL_FONT_SIZE, Theme};
use gpui::{
    App, Entity, InteractiveElement, IntoElement, ParentElement, Role, StatefulInteractiveElement,
    Styled, div, px,
};

const HEIGHT: f32 = 28.0;

pub fn status_bar(
    chapter: &Entity<Chapter>,
    words: &WordCount,
    cx: &App,
) -> impl IntoElement + use<> {
    let theme = Theme::of(cx);
    let state = state_text(&chapter.read(cx).state());
    let words = words.text().unwrap_or_default();
    div()
        .id("status-bar")
        .role(Role::Group)
        .aria_label("Status")
        .h(px(HEIGHT))
        .flex_none()
        .px(px(12.0))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .border_t_1()
        .border_color(theme.border)
        .bg(theme.surface)
        .text_size(SMALL_FONT_SIZE)
        .text_color(theme.muted)
        .child(label("words", words))
        .child(label("save-state", state.to_owned()))
}

fn label(id: &'static str, text: String) -> impl IntoElement {
    let selector = text.clone();
    div()
        .id(id)
        .debug_selector(move || selector)
        .role(Role::Label)
        .aria_label(text.clone())
        .child(text)
}

fn state_text(state: &SaveState) -> &'static str {
    match state {
        SaveState::Saved => "Saved",
        SaveState::Saving => "Saving…",
        SaveState::OnThisComputerOnly => "Saved on this computer only",
        SaveState::Gone => "The file has disappeared",
        SaveState::NotSaved(_) => "Not saved",
    }
}
