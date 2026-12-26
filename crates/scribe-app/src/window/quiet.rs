use super::main_window::MainWindow;
use super::status::state_text;
use crate::files::SaveState;
use crate::keys::Keys;
use crate::theme::{RADIUS, SMALL_FONT_SIZE, Theme};
use gpui::{
    AnyElement, App, Context, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, Task, Window, div, px, rgb,
};
use std::time::Duration;

pub const SWITCH_QUIET: &str = "view.distractionFree.toggle";
const HINT_SHOWN_FOR: Duration = Duration::from_secs(4);
const FAILED: u32 = 0x00e5_534b;

pub struct Quiet {
    shows_chapters: bool,
    shows_outline: bool,
    shows_settings: bool,
    was_full_screen: bool,
    has_reached_full_screen: bool,
    hint: Option<Task<()>>,
}

impl MainWindow {
    pub(super) const fn is_quiet(&self) -> bool {
        self.quiet.is_some()
    }

    pub(super) fn switch_quiet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_quiet() {
            self.end_quiet(window, cx);
        } else {
            self.start_quiet(window, cx);
        }
    }

    fn start_quiet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let hint = cx.spawn(async move |main, cx| {
            cx.background_executor().timer(HINT_SHOWN_FOR).await;
            let _ = main.update(cx, |main, cx| {
                if let Some(quiet) = &mut main.quiet {
                    quiet.hint = None;
                }
                cx.notify();
            });
        });
        let quiet = Quiet {
            shows_chapters: self.side.shows_chapters(),
            shows_outline: self.side.shows_outline(),
            shows_settings: self.settings.is_some(),
            was_full_screen: window.is_fullscreen(),
            has_reached_full_screen: window.is_fullscreen(),
            hint: Some(hint),
        };
        self.show_panels(false, false, false, window, cx);
        if !quiet.was_full_screen {
            window.toggle_fullscreen();
        }
        self.quiet = Some(quiet);
        self.show_quiet(window, cx);
    }

    fn end_quiet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(quiet) = self.quiet.take() else {
            return;
        };
        if !quiet.was_full_screen && window.is_fullscreen() {
            window.toggle_fullscreen();
        }
        self.show_panels(
            quiet.shows_chapters,
            quiet.shows_outline,
            quiet.shows_settings,
            window,
            cx,
        );
        self.show_quiet(window, cx);
    }

    fn show_panels(
        &mut self,
        chapters: bool,
        outline: bool,
        settings: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.side.shows_chapters() != chapters {
            self.switch_chapters(window, cx);
        }
        if self.side.shows_outline() != outline {
            self.switch_outline(window, cx);
        }
        self.show_settings(settings, window, cx);
    }

    fn show_quiet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.wear_settings(cx);
        self.settle_focus(window, cx);
    }

    pub(super) fn quiet_follows_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_full_screen = window.is_fullscreen();
        let Some(quiet) = &mut self.quiet else {
            return;
        };
        if is_full_screen {
            quiet.has_reached_full_screen = true;
        } else if quiet.has_reached_full_screen {
            self.end_quiet(window, cx);
        }
    }

    pub(super) fn quiet_status(&self, cx: &App) -> Option<AnyElement> {
        let quiet = self.quiet.as_ref()?;
        let state = self.project().read(cx).current();
        let state = state.map(|chapter| chapter.read(cx).state());
        let trouble = state.filter(|state| {
            matches!(
                state,
                SaveState::NotSaved(_) | SaveState::OnThisComputerOnly | SaveState::Gone
            )
        });
        let has_failed = trouble.is_some();
        let trouble = trouble.map(|state| state_text(&state).to_owned());
        let vim = self.vim_status(cx).map(|vim| vim.text);
        let vim = vim.filter(|text| !text.is_empty());
        let hint = quiet.hint.as_ref().map(|_| {
            let keys = cx.global::<Keys>().shown_for(SWITCH_QUIET);
            format!("{keys} leaves distraction-free mode")
        });
        let text = SharedString::from(trouble.or(vim).or(hint)?);
        let theme = Theme::of(cx);
        let selector = text.clone();
        let status = div()
            .id("quiet-status")
            .debug_selector(|| "quiet-status".into())
            .role(Role::Status)
            .aria_label(text.clone())
            .occlude()
            .flex_none()
            .px(px(10.0))
            .py(px(5.0))
            .rounded(RADIUS)
            .border_1()
            .border_color(if has_failed {
                rgb(FAILED).into()
            } else {
                theme.border
            })
            .bg(theme.popup)
            .text_size(SMALL_FONT_SIZE)
            .child(
                div()
                    .truncate()
                    .debug_selector(move || selector.to_string())
                    .child(text),
            );
        Some(status.into_any_element())
    }
}
