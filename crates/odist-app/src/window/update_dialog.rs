use super::button::button;
use super::dialogs::{Dismiss, frame, heading};
use super::main_window::{MainWindow, NAME, Question};
use crate::theme::{RADIUS, Theme};
use crate::updates::{RELEASES_PAGE, Updates, VERSION, in_plain_words, updates};
use gpui::accesskit::Live;
use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Render, Role, Stateful,
    StatefulInteractiveElement, Styled, Task, Window, div, px, relative,
};
use gpui_component::FocusTrapElement;
use odist_update::{Offer, UpdateError, Version};
use odist_workspace::Switch;
use std::ops::ControlFlow;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

const WIDTH: f32 = 440.0;
const BAR_HEIGHT: f32 = 6.0;
const BETWEEN_LOOKS: Duration = Duration::from_millis(100);
const BYTES_PER_MEGABYTE: f64 = 1_000_000.0;
const FOUND: &str = "New version found";
const UPDATE: &str = "Update and restart";
const LATER: &str = "Later";
const NOT_ABLE: &str = "This copy of Odist can't update itself.";
const NOT_STARTED: &str = "The new version could not be started, and neither could this one. \
                           Start Odist yourself.";

#[derive(Default)]
struct Download {
    received: AtomicU64,
    is_stopped: AtomicBool,
}

impl Download {
    fn go_on(&self, received: u64) -> ControlFlow<()> {
        self.received.store(received, Ordering::Relaxed);
        if self.is_stopped.load(Ordering::Relaxed) {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    }
}

enum Step {
    Looking,
    UpToDate,
    Found(Offer),
    Fetching(Offer),
    Starting(Version),
    Failed(String),
}

pub enum UpdateEvent {
    Fetched(Version),
    Closed,
}

pub struct UpdateDialog {
    updates: Option<Arc<dyn Updates>>,
    step: Step,
    download: Arc<Download>,
    container: FocusHandle,
    buttons: [FocusHandle; 2],
    work: Option<Task<()>>,
    watching: Option<Task<()>>,
}

impl EventEmitter<UpdateEvent> for UpdateDialog {}

impl Drop for UpdateDialog {
    fn drop(&mut self) {
        self.download.is_stopped.store(true, Ordering::Relaxed);
    }
}

impl UpdateDialog {
    fn at(step: Step, cx: &mut Context<Self>) -> Self {
        Self {
            updates: updates(cx),
            step,
            download: Arc::default(),
            container: cx.focus_handle(),
            buttons: [cx.focus_handle(), cx.focus_handle()],
            work: None,
            watching: None,
        }
    }

    fn looking(cx: &mut Context<Self>) -> Self {
        let mut dialog = Self::at(Step::Looking, cx);
        let Some(updates) = dialog.updates.clone() else {
            dialog.step = Step::Failed(NOT_ABLE.into());
            return dialog;
        };
        let looking = cx.background_spawn(async move { updates.look() });
        dialog.work = Some(cx.spawn(async move |dialog, cx| {
            let found = looking.await;
            let _ = dialog.update(cx, |dialog, cx| {
                dialog.go_to(
                    match found {
                        Ok(Some(offer)) => Step::Found(offer),
                        Ok(None) => Step::UpToDate,
                        Err(error) => Step::Failed(in_plain_words(&error)),
                    },
                    cx,
                );
            });
        }));
        dialog
    }

    fn go_to(&mut self, step: Step, cx: &mut Context<Self>) {
        self.step = step;
        self.watching = None;
        cx.notify();
    }

    fn fetch(&mut self, offer: Offer, window: &mut Window, cx: &mut Context<Self>) {
        let Some(updates) = self.updates.clone() else {
            return;
        };
        let (download, wanted) = (self.download.clone(), offer.clone());
        let fetching = cx.background_spawn(async move {
            updates.fetch(&wanted, &mut |received| download.go_on(received))
        });
        let version = offer.version.clone();
        self.go_to(Step::Fetching(offer), cx);
        window.focus(&self.buttons[0], cx);
        self.work = Some(cx.spawn(async move |dialog, cx| {
            let fetched = fetching.await;
            let _ = dialog.update(cx, |dialog, cx| match fetched {
                Ok(()) => cx.emit(UpdateEvent::Fetched(version)),
                Err(error) => dialog.go_to(Step::Failed(in_plain_words(&error)), cx),
            });
        }));
        self.watching = Some(cx.spawn(async move |dialog, cx| {
            loop {
                cx.background_executor().timer(BETWEEN_LOOKS).await;
                if dialog.update(cx, |_, cx| cx.notify()).is_err() {
                    return;
                }
            }
        }));
    }

    fn can_close(&self) -> bool {
        !matches!(self.step, Step::Starting(_))
    }

    fn close(&self, cx: &mut Context<Self>) {
        if self.can_close() {
            cx.emit(UpdateEvent::Closed);
        }
    }

    fn text(&self) -> String {
        match &self.step {
            Step::Looking => "Looking for a new version…".into(),
            Step::UpToDate => format!("{NAME} {VERSION} is the newest version."),
            Step::Found(_) => FOUND.into(),
            Step::Fetching(offer) => format!("Downloading {NAME} {}…", offer.version),
            Step::Starting(version) => format!("Starting {NAME} {version}…"),
            Step::Failed(problem) => problem.clone(),
        }
    }

    fn progress(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let Step::Fetching(offer) = &self.step else {
            return None;
        };
        let theme = Theme::of(cx);
        let received = self.download.received.load(Ordering::Relaxed);
        let part = received as f64 / offer.file.size.max(1) as f64;
        let told = format!("{} of {}", megabytes(received), megabytes(offer.file.size));
        let bar = div()
            .h(px(BAR_HEIGHT))
            .w_full()
            .rounded(RADIUS)
            .bg(theme.control)
            .child(
                div()
                    .h_full()
                    .rounded(RADIUS)
                    .bg(theme.accent)
                    .w(relative(part.min(1.0) as f32)),
            );
        let shown = div()
            .id("update-progress")
            .role(Role::ProgressIndicator)
            .aria_label(told.clone())
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(bar)
            .child(div().text_color(theme.muted).child(told));
        Some(shown)
    }

    fn buttons(&self, cx: &mut Context<Self>) -> Vec<Stateful<gpui::Div>> {
        let [first, second] = &self.buttons;
        let closing = |label: &'static str, focus: &FocusHandle, cx: &mut Context<Self>| {
            button("close", label, focus, cx)
                .on_click(cx.listener(|dialog, _, _, cx| dialog.close(cx)))
        };
        match &self.step {
            Step::Looking | Step::Fetching(_) => vec![closing("Cancel", first, cx)],
            Step::UpToDate => vec![closing("Close", first, cx)],
            Step::Found(offer) => {
                let offer = offer.clone();
                let update = button("update", UPDATE, first, cx).on_click(cx.listener(
                    move |dialog, _, window, cx| {
                        dialog.fetch(offer.clone(), window, cx);
                    },
                ));
                vec![update, closing(LATER, second, cx)]
            }
            Step::Starting(_) => vec![],
            Step::Failed(_) => {
                let page = button("page", "Open the download page", second, cx)
                    .on_click(|_, _, cx| cx.open_url(RELEASES_PAGE));
                vec![closing("Close", first, cx), page]
            }
        }
    }
}

fn megabytes(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / BYTES_PER_MEGABYTE)
}

impl Focusable for UpdateDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        if self.can_close() {
            self.buttons[0].clone()
        } else {
            self.container.clone()
        }
    }
}

impl Render for UpdateDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let selector = format!("update-{text}");
        let told = div()
            .id("update-text")
            .debug_selector(move || selector)
            .role(Role::Status)
            .aria_label(text.clone())
            .child(text);
        frame(WIDTH, cx)
            .role(Role::Dialog)
            .aria_label("Updates")
            .debug_selector(|| "update-dialog".into())
            .on_action(cx.listener(|dialog, _: &Dismiss, _, cx| dialog.close(cx)))
            .child(heading("Updates"))
            .child(told)
            .children(self.progress(cx))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.0))
                    .children(self.buttons(cx)),
            )
            .focus_trap("updates", &self.container)
    }
}

pub(super) struct FoundUpdate {
    offer: Offer,
    buttons: [FocusHandle; 2],
}

pub(super) struct Restart {
    version: Version,
    open: Option<PathBuf>,
}

impl MainWindow {
    pub(super) fn check_for_updates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_dialog() {
            return;
        }
        self.accept_typed_settings(window, cx);
        self.found = None;
        let dialog = cx.new(UpdateDialog::looking);
        self.show_updates(dialog, window, cx);
    }

    fn update_to_found(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_dialog() {
            return;
        }
        let Some(found) = self.found.take() else {
            return;
        };
        self.accept_typed_settings(window, cx);
        let offer = found.offer;
        let dialog = cx.new(|cx| UpdateDialog::at(Step::Found(offer.clone()), cx));
        self.show_updates(dialog.clone(), window, cx);
        dialog.update(cx, |dialog, cx| dialog.fetch(offer, window, cx));
    }

    fn dismiss_found(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.found = None;
        self.settle_focus(window, cx);
        cx.notify();
    }

    pub(super) fn found_update(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let [first, second] = &self.found.as_ref()?.buttons;
        let update = button("found-update", UPDATE, first, cx)
            .on_click(cx.listener(|main, _, window, cx| main.update_to_found(window, cx)));
        let later = button("found-later", LATER, second, cx)
            .on_click(cx.listener(|main, _, window, cx| main.dismiss_found(window, cx)));
        let theme = Theme::of(cx);
        let notice = div()
            .id("found-update-notice")
            .debug_selector(|| "found-update".into())
            .role(Role::Status)
            .aria_label(FOUND)
            .a11y_synthetic_children(|tree| tree.parent_node().set_live(Live::Polite))
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(12.0))
            .py(px(8.0))
            .rounded(RADIUS)
            .border_1()
            .border_color(theme.border)
            .bg(theme.surface)
            .text_color(theme.text)
            .child(FOUND)
            .child(update)
            .child(later);
        Some(notice.into_any_element())
    }

    fn show_updates(
        &mut self,
        dialog: Entity<UpdateDialog>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let answer = cx.subscribe_in(&dialog, window, |main, _, event, window, cx| {
            main.close_dialog(window, cx);
            if let UpdateEvent::Fetched(version) = event {
                main.finish_for_update(version.clone(), window, cx);
            }
        });
        self.ask(Question::Update(dialog), answer, window, cx);
    }

    fn finish_for_update(&mut self, version: Version, window: &mut Window, cx: &mut Context<Self>) {
        let project = self.project().read(cx);
        let chapter = project.current();
        let chapter = chapter.map(|chapter| chapter.read(cx).path().to_owned());
        let open = chapter.or_else(|| project.folder().map(ToOwned::to_owned));
        self.restart = Some(Restart { version, open });
        self.project()
            .clone()
            .update(cx, |project, cx| project.finish(window, cx));
    }

    pub(super) fn restart_updated(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((restart, updates)) = self.restart.take().zip(updates(cx)) else {
            return false;
        };
        let dialog = cx.new(|cx| UpdateDialog::at(Step::Starting(restart.version), cx));
        let shown = dialog.clone();
        let answer = cx.subscribe_in(&dialog, window, |main, _, _: &UpdateEvent, window, _| {
            main.leave(window);
        });
        self.drop_dialog();
        self.ask(Question::Update(dialog), answer, window, cx);
        let restarting =
            cx.background_spawn(async move { updates.restart(restart.open.as_deref()) });
        cx.spawn_in(window, async move |main, cx| {
            let restarted: Result<_, UpdateError> = restarting.await;
            let _ = main.update_in(cx, |main, window, cx| match restarted {
                Ok(_) => main.leave(window),
                Err(_) => {
                    shown.update(cx, |dialog, cx| {
                        dialog.go_to(Step::Failed(NOT_STARTED.into()), cx);
                    });
                    main.settle_focus(window, cx);
                }
            });
        })
        .detach();
        true
    }

    pub(super) fn look_for_updates_at_start(&mut self, cx: &mut Context<Self>) {
        let settings = self.project().read(cx).settings();
        let is_wanted = settings.is_some_and(|settings| settings.is_on(Switch::UpdateCheck));
        if self.has_looked_for_updates {
            return;
        }
        self.has_looked_for_updates = true;
        let Some(updates) = updates(cx).filter(|_| is_wanted) else {
            return;
        };
        let looking = cx.background_spawn(async move { updates.look() });
        cx.spawn(async move |main, cx| {
            if let Ok(Some(offer)) = looking.await {
                let _ = main.update(cx, |main, cx| {
                    let buttons = [cx.focus_handle(), cx.focus_handle()];
                    main.found = Some(FoundUpdate { offer, buttons });
                    cx.notify();
                });
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_closed_window_stops_the_download() {
        let download = Download::default();
        assert!(download.go_on(5).is_continue());
        assert_eq!(download.received.load(Ordering::Relaxed), 5);
        download.is_stopped.store(true, Ordering::Relaxed);
        assert!(download.go_on(6).is_break());
    }
}
