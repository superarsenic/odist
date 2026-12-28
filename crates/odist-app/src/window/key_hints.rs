use super::main_window::MainWindow;
use super::vim::written;
use crate::keys::CommandHost;
use crate::platform::room_in;
use crate::theme::px;
use crate::theme::{Theme, small_font_size};
use crate::theme::{in_units, space};
use gpui::{
    App, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Pixels, Role,
    StatefulInteractiveElement, Styled, Task, Window, div,
};
use odist_commands::{Command, Hint, HintSection, in_sections};
use odist_workspace::Switch;
use std::time::Duration;

const DELAY: Duration = Duration::from_millis(250);
const COLUMN_WIDTH: f32 = 226.0;
const COLUMN_GAP: f32 = 16.0;
const MOST_COLUMNS: usize = 4;
const PADDING: f32 = 18.0;
const ROOM_BESIDE: f32 = 16.0;
const ROOM_BELOW: f32 = 12.0;
const KEY_HEIGHT: f32 = 22.0;
const LEAST_KEY_WIDTH: f32 = 24.0;
const ROWS_OF_TITLE: f32 = 1.5;
const STEP_OF_LIMIT: f32 = 0.5;

#[derive(Default)]
pub struct KeyHints {
    sections: Vec<HintSection>,
    is_due: bool,
    waiting: Option<Task<()>>,
}

fn rows_of(section: &HintSection) -> f32 {
    section.hints.len() as f32 + ROWS_OF_TITLE
}

fn filled(sections: &[HintSection], limit: f32) -> Vec<Vec<&HintSection>> {
    let mut columns: Vec<(f32, Vec<&HintSection>)> = Vec::new();
    for section in sections {
        let rows = rows_of(section);
        match columns.iter_mut().find(|(used, _)| used + rows <= limit) {
            Some((used, column)) => {
                *used += rows;
                column.push(section);
            }
            None => columns.push((rows, vec![section])),
        }
    }
    columns.into_iter().map(|(_, column)| column).collect()
}

fn packed(sections: &[HintSection], most_columns: usize) -> Vec<Vec<&HintSection>> {
    let mut limit = sections.iter().map(rows_of).fold(0.0, f32::max);
    loop {
        let columns = filled(sections, limit);
        if columns.len() <= most_columns.max(1) {
            return columns;
        }
        limit += STEP_OF_LIMIT;
    }
}

fn columns_in(width: Pixels) -> usize {
    let room = in_units(width) - 2.0 * (ROOM_BESIDE + PADDING) + COLUMN_GAP;
    ((room / (COLUMN_WIDTH + COLUMN_GAP)) as usize).clamp(1, MOST_COLUMNS)
}

fn keys_shown(keys: &str) -> String {
    if keys == " " {
        return "Space".to_owned();
    }
    written(&keys.chars().collect::<Vec<_>>())
}

impl MainWindow {
    pub(super) fn follow_key_hints(
        &mut self,
        hints: Vec<Hint>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let sections = in_sections(hints);
        let shown = &mut self.key_hints;
        if shown.sections == sections {
            return;
        }
        shown.sections = sections;
        if shown.sections.is_empty() {
            *shown = KeyHints::default();
        } else if !shown.is_due && shown.waiting.is_none() {
            shown.waiting = Some(cx.spawn_in(window, async move |main, cx| {
                cx.background_executor().timer(DELAY).await;
                let _ = main.update(cx, |main, cx| {
                    main.key_hints.is_due = true;
                    main.key_hints.waiting = None;
                    cx.notify();
                });
            }));
        }
        cx.notify();
    }

    pub(super) fn key_hints(
        &self,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement> {
        let is_wanted = self.has_vim(cx) && self.is_shown(Switch::VimKeyHints, cx);
        if !is_wanted || !self.key_hints.is_due || self.has_dialog() {
            return None;
        }
        let theme = Theme::of(cx);
        let most = columns_in(room_in(window).width);
        let columns = packed(&self.key_hints.sections, most);
        let panel = div()
            .id("key-hints")
            .debug_selector(|| "key-hints".into())
            .role(Role::Group)
            .aria_label("Key hints")
            .occlude()
            .max_h_full()
            .overflow_hidden()
            .flex()
            .gap(px(COLUMN_GAP))
            .px(px(PADDING))
            .py(space(14.0))
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popup)
            .children(columns.into_iter().map(|column| {
                div()
                    .w(px(COLUMN_WIDTH))
                    .flex()
                    .flex_col()
                    .gap(space(12.0))
                    .children(
                        column
                            .into_iter()
                            .map(|section| self.section_of(section, cx)),
                    )
            }));
        let place = div()
            .absolute()
            .top(px(0.0))
            .bottom(px(ROOM_BELOW))
            .left(px(ROOM_BESIDE))
            .right(px(ROOM_BESIDE))
            .flex()
            .justify_center()
            .items_end()
            .child(panel);
        Some(place)
    }

    fn can_follow(&self, hint: &Hint, cx: &App) -> bool {
        let Some(id) = hint.command.as_deref() else {
            return true;
        };
        match Command::find(id) {
            Some(command) => self.can_run(command, cx),
            None => self.can_run_own(id, cx),
        }
    }

    fn section_of(&self, section: &HintSection, cx: &App) -> impl IntoElement + use<> {
        let theme = Theme::of(cx);
        let title = section.title;
        div()
            .debug_selector(move || format!("hints-{title}"))
            .flex()
            .flex_col()
            .gap(px(3.0))
            .child(
                div()
                    .text_size(small_font_size())
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.muted)
                    .child(title),
            )
            .children(
                section
                    .hints
                    .iter()
                    .map(|hint| row_of(hint, self.can_follow(hint, cx), &theme)),
            )
    }
}

fn row_of(hint: &Hint, can_follow: bool, theme: &Theme) -> impl IntoElement + use<> {
    let color = match (can_follow, hint.group) {
        (false, _) => theme.muted,
        (true, true) => theme.accent,
        (true, false) => theme.text,
    };
    let label = if hint.group {
        format!("+{}", hint.label)
    } else {
        hint.label.clone()
    };
    let selector = label.clone();
    let key = div()
        .flex_none()
        .min_w(px(LEAST_KEY_WIDTH))
        .h(px(KEY_HEIGHT))
        .px(px(6.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme.small_radius)
        .border_1()
        .border_color(theme.border)
        .bg(theme.control)
        .child(keys_shown(&hint.keys));
    div()
        .debug_selector(move || format!("hint-{selector}"))
        .flex()
        .items_center()
        .gap(space(8.0))
        .child(key)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(color)
                .child(label),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn section(title: &'static str, hints: usize) -> HintSection {
        HintSection {
            title,
            hints: vec![Hint::default(); hints],
        }
    }

    fn titles(columns: &[Vec<&HintSection>]) -> Vec<Vec<&'static str>> {
        let titles = |column: &Vec<&HintSection>| column.iter().map(|part| part.title).collect();
        columns.iter().map(titles).collect()
    }

    #[test]
    fn short_sections_share_a_column() {
        let sections = [section("a", 8), section("b", 3), section("c", 3)];
        assert_eq!(titles(&packed(&sections, 4)), [vec!["a"], vec!["b", "c"]]);
    }

    #[test]
    fn sections_never_need_more_columns_than_there_are() {
        let sections = [section("a", 5), section("b", 5), section("c", 5)];
        for most in 0..5 {
            let columns = packed(&sections, most);
            assert!(columns.len() <= most.max(1));
            assert_eq!(columns.iter().map(Vec::len).sum::<usize>(), 3);
        }
    }

    #[test]
    fn a_narrow_window_has_one_column_and_a_wide_one_four() {
        assert_eq!(columns_in(px(200.0)), 1);
        assert_eq!(columns_in(px(640.0)), 2);
        assert_eq!(columns_in(px(3000.0)), 4);
    }

    #[test]
    fn keys_without_a_sign_are_named() {
        assert_eq!(keys_shown(" "), "Space");
        assert_eq!(keys_shown("\u{4}"), "^D");
        assert_eq!(keys_shown("g"), "g");
    }
}
