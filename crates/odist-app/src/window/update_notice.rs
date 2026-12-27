use super::button::button;
use super::dialogs::{Dismiss, frame};
use super::main_window::{MainWindow, NAME, Question};
use crate::theme::Theme;
use crate::theme::{px, space};
use crate::updates::{RELEASES_PAGE, Updates, VERSION, in_plain_words, updates};
use gpui::accesskit::Live;
use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, Role, Stateful, StatefulInteractiveElement, Styled,
    Subscription, Task, Window, div, relative,
};
use odist_update::{Offer, UpdateError, Version};
use odist_workspace::Switch;
use std::ops::ControlFlow;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

const WIDTH: f32 = 390.0;
const AROUND: f32 = 12.0;
const FROM_EDGE: f32 = 16.0;
const ABOVE_THE_STATUS: f32 = 44.0;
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
    Found(Offer),
    Fetching(Offer),
    Ready(Version),
    Starting(Version),
    Failed(String),
}

pub enum UpdateEvent {
    Newest,
    Began,
    Fetched,
    Closed,
}

pub struct UpdateNotice {
    updates: Option<Arc<dyn Updates>>,
    step: Step,
    download: Arc<Download>,
    container: FocusHandle,
    buttons: [FocusHandle; 2],
    work: Option<Task<()>>,
    watching: Option<Task<()>>,
}

impl EventEmitter<UpdateEvent> for UpdateNotice {}

impl Drop for UpdateNotice {
    fn drop(&mut self) {
        self.download.is_stopped.store(true, Ordering::Relaxed);
    }
}

impl UpdateNotice {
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
        let mut notice = Self::at(Step::Looking, cx);
        let Some(updates) = notice.updates.clone() else {
            notice.step = Step::Failed(NOT_ABLE.into());
            return notice;
        };
        let looking = cx.background_spawn(async move { updates.look() });
        notice.work = Some(cx.spawn(async move |notice, cx| {
            let found = looking.await;
            let _ = notice.update(cx, |notice, cx| match found {
                Ok(Some(offer)) => notice.go_to(Step::Found(offer), cx),
                Ok(None) => cx.emit(UpdateEvent::Newest),
                Err(error) => notice.go_to(Step::Failed(in_plain_words(&error)), cx),
            });
        }));
        notice
    }

    fn go_to(&mut self, step: Step, cx: &mut Context<Self>) {
        self.step = step;
        self.watching = None;
        cx.notify();
    }

    fn fetch(&mut self, offer: Offer, cx: &mut Context<Self>) {
        let Some(updates) = self.updates.clone() else {
            return;
        };
        let (download, wanted) = (self.download.clone(), offer.clone());
        let fetching = cx.background_spawn(async move {
            updates.fetch(&wanted, &mut |received| download.go_on(received))
        });
        let version = offer.version.clone();
        self.go_to(Step::Fetching(offer), cx);
        cx.emit(UpdateEvent::Began);
        self.work = Some(cx.spawn(async move |notice, cx| {
            let fetched = fetching.await;
            let _ = notice.update(cx, |notice, cx| match fetched {
                Ok(()) => {
                    notice.go_to(Step::Ready(version), cx);
                    cx.emit(UpdateEvent::Fetched);
                }
                Err(error) => notice.go_to(Step::Failed(in_plain_words(&error)), cx),
            });
        }));
        self.watching = Some(cx.spawn(async move |notice, cx| {
            loop {
                cx.background_executor().timer(BETWEEN_LOOKS).await;
                if notice.update(cx, |_, cx| cx.notify()).is_err() {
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
            Step::Found(_) => FOUND.into(),
            Step::Fetching(offer) => format!("Downloading {NAME} {}…", offer.version),
            Step::Ready(version) => format!("{NAME} {version} is ready."),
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
            .rounded(theme.radius)
            .bg(theme.control)
            .child(
                div()
                    .h_full()
                    .rounded(theme.radius)
                    .bg(theme.accent)
                    .w(relative(part.min(1.0) as f32)),
            );
        let shown = div()
            .id("update-progress")
            .role(Role::ProgressIndicator)
            .aria_label(told.clone())
            .flex()
            .flex_col()
            .gap(space(6.0))
            .child(bar)
            .child(div().text_color(theme.muted).child(told));
        Some(shown)
    }

    fn buttons(&self, cx: &mut Context<Self>) -> Vec<Stateful<gpui::Div>> {
        let [first, second] = &self.buttons;
        let closing = |label: &'static str, focus: &FocusHandle, cx: &mut Context<Self>| {
            button("close", label, focus, cx)
                .on_click(cx.listener(|notice, _, _, cx| notice.close(cx)))
        };
        match &self.step {
            Step::Looking | Step::Fetching(_) | Step::Ready(_) => {
                vec![closing("Cancel", first, cx)]
            }
            Step::Found(offer) => {
                let offer = offer.clone();
                let update = button("update", UPDATE, first, cx)
                    .on_click(cx.listener(move |notice, _, _, cx| notice.fetch(offer.clone(), cx)));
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

impl Focusable for UpdateNotice {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        if self.can_close() {
            self.buttons[0].clone()
        } else {
            self.container.clone()
        }
    }
}

impl Render for UpdateNotice {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let selector = format!("update-{text}");
        let told = div()
            .debug_selector(move || selector)
            .flex_1()
            .min_w(px(120.0))
            .child(text.clone());
        let buttons = div().flex().gap(space(8.0)).children(self.buttons(cx));
        frame(WIDTH, cx)
            .p(px(AROUND))
            .occlude()
            .role(Role::Status)
            .aria_label(text)
            .a11y_synthetic_children(|tree| tree.parent_node().set_live(Live::Polite))
            .debug_selector(|| "update-notice".into())
            .track_focus(&self.container)
            .on_action(cx.listener(|notice, _: &Dismiss, _, cx| notice.close(cx)))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_end()
                    .gap(space(8.0))
                    .child(told)
                    .child(buttons),
            )
            .children(self.progress(cx))
    }
}

pub(super) fn in_the_corner(notice: Entity<UpdateNotice>) -> impl IntoElement {
    div()
        .absolute()
        .inset_0()
        .occlude()
        .flex()
        .items_end()
        .pl(px(FROM_EDGE))
        .pb(px(ABOVE_THE_STATUS))
        .child(notice)
}

pub(super) struct Updating {
    notice: Entity<UpdateNotice>,
    _answer: Subscription,
}

impl Updating {
    pub(super) fn notice(&self) -> Entity<UpdateNotice> {
        self.notice.clone()
    }
}

pub(super) struct Restart {
    version: Version,
    open: Option<PathBuf>,
}

impl MainWindow {
    pub(super) fn check_for_updates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(updating) = &self.updating {
            window.focus(&updating.notice.focus_handle(cx), cx);
            return;
        }
        let notice = cx.new(UpdateNotice::looking);
        self.show_updating(notice, window, cx);
    }

    fn show_updating(
        &mut self,
        notice: Entity<UpdateNotice>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let answer = cx.subscribe_in(&notice, window, |main, _, event, window, cx| match event {
            UpdateEvent::Newest => {
                main.end_updating(window, cx);
                let text = format!("{NAME} {VERSION} is the newest version.");
                main.messages.update(cx, |bar, cx| bar.show(text, cx));
            }
            UpdateEvent::Began => main.settle_focus(window, cx),
            UpdateEvent::Fetched => main.finish_for_update(window, cx),
            UpdateEvent::Closed => main.end_updating(window, cx),
        });
        self.updating = Some(Updating {
            notice,
            _answer: answer,
        });
        cx.notify();
    }

    fn end_updating(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(updating) = self.updating.take() else {
            return;
        };
        let container = updating.notice.read(cx).container.clone();
        if container.contains_focused(window, cx) {
            self.settle_focus(window, cx);
        }
        cx.notify();
    }

    pub(super) fn finish_for_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(updating) = self.updating.as_ref().filter(|_| !self.has_dialog()) else {
            return;
        };
        let Step::Ready(version) = &updating.notice.read(cx).step else {
            return;
        };
        let version = version.clone();
        self.accept_typed_settings(window, cx);
        self.end_updating(window, cx);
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
        let notice = cx.new(|cx| UpdateNotice::at(Step::Starting(restart.version), cx));
        let shown = notice.clone();
        let answer = cx.subscribe_in(&notice, window, |main, _, _: &UpdateEvent, window, _| {
            main.leave(window);
        });
        self.drop_dialog();
        self.ask(Question::Update(notice), answer, window, cx);
        let restarting =
            cx.background_spawn(async move { updates.restart(restart.open.as_deref()) });
        cx.spawn_in(window, async move |main, cx| {
            let restarted: Result<_, UpdateError> = restarting.await;
            let _ = main.update_in(cx, |main, window, cx| match restarted {
                Ok(_) => main.leave(window),
                Err(_) => {
                    shown.update(cx, |notice, cx| {
                        notice.go_to(Step::Failed(NOT_STARTED.into()), cx);
                    });
                    main.settle_focus(window, cx);
                }
            });
        })
        .detach();
        true
    }

    pub(super) fn look_for_updates_at_start(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
        cx.spawn_in(window, async move |main, cx| {
            if let Ok(Some(offer)) = looking.await {
                let _ = main.update_in(cx, |main, window, cx| {
                    if main.updating.is_none() {
                        let notice = cx.new(|cx| UpdateNotice::at(Step::Found(offer), cx));
                        main.show_updating(notice, window, cx);
                    }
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
