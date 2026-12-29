use super::brand_note::brand_note;
use super::button::button;
use super::dialogs::{Dismiss, KEYS, frame};
use super::main_window::{MainWindow, NAME, Question};
use super::toolbar::icon;
use crate::files::OpenProjects;
use crate::platform::room_in;
use crate::theme::{Theme, in_units, px, row_height, small_font_size, space};
use crate::updates::{RELEASES_PAGE, Updates, VERSION, in_plain_words, updates};
use gpui::accesskit::Live;
use gpui::{
    AnyElement, App, AppContext, Context, Div, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, MouseButton, ParentElement, Render, Role, SharedString,
    Stateful, StatefulInteractiveElement, Styled, Subscription, Task, Window, div,
    prelude::FluentBuilder, transparent_black,
};
use gpui_component::progress::ProgressCircle;
use gpui_component::tooltip::Tooltip;
use odist_update::{Offer, UpdateError, Version};
use odist_workspace::Switch;
use std::ops::ControlFlow;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

const HEIGHT: f32 = 24.0;
const ICON: f32 = 14.0;
const CROSS: f32 = 11.0;
const RING: f32 = 12.0;
const ROOM_FOR_WORDS: f32 = 720.0;
const WARNING_WIDTH: f32 = 390.0;
const AROUND: f32 = 12.0;
const FROM_EDGE: f32 = 16.0;
const ABOVE_THE_STATUS: f32 = 44.0;
const BETWEEN_LOOKS: Duration = Duration::from_millis(100);
const NEWEST_SHOWN_FOR: Duration = Duration::from_secs(4);
const BYTES_PER_MEGABYTE: f64 = 1_000_000.0;
const OPEN_PAGE: &str = "Open the download page";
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
    Newest,
    Found(Offer),
    Fetching(Offer),
    Ready(Version),
    Starting(Version),
    Failed(String),
}

pub enum UpdateEvent {
    Began,
    Failed(String),
    Restart,
    Hidden,
    Closed,
}

pub struct UpdateNotice {
    updates: Option<Arc<dyn Updates>>,
    step: Step,
    is_hidden: bool,
    download: Arc<Download>,
    container: FocusHandle,
    action: FocusHandle,
    cross: FocusHandle,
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
            is_hidden: false,
            download: Arc::default(),
            container: cx.focus_handle(),
            action: cx.focus_handle(),
            cross: cx.focus_handle(),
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
                Ok(None) => notice.go_to(Step::Newest, cx),
                Err(error) => notice.fail(&error, cx),
            });
            cx.background_executor().timer(NEWEST_SHOWN_FOR).await;
            let _ = notice.update(cx, |notice, cx| {
                if notice.is_newest() {
                    cx.emit(UpdateEvent::Closed);
                }
            });
        }));
        notice
    }

    fn go_to(&mut self, step: Step, cx: &mut Context<Self>) {
        self.step = step;
        self.watching = None;
        cx.notify();
    }

    fn fail(&mut self, error: &UpdateError, cx: &mut Context<Self>) {
        let problem = in_plain_words(error);
        self.go_to(Step::Failed(problem.clone()), cx);
        cx.emit(UpdateEvent::Failed(problem));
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
                Ok(()) => notice.go_to(Step::Ready(version), cx),
                Err(error) => notice.fail(&error, cx),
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

    fn is_newest(&self) -> bool {
        matches!(self.step, Step::Newest)
    }

    fn act(&mut self, cx: &mut Context<Self>) {
        match &self.step {
            Step::Found(offer) => {
                let offer = offer.clone();
                self.fetch(offer, cx);
            }
            Step::Ready(_) => cx.emit(UpdateEvent::Restart),
            Step::Failed(_) => cx.open_url(RELEASES_PAGE),
            Step::Looking | Step::Newest | Step::Fetching(_) | Step::Starting(_) => {}
        }
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        match self.step {
            Step::Starting(_) => {}
            Step::Ready(_) => {
                self.is_hidden = true;
                cx.emit(UpdateEvent::Hidden);
                cx.notify();
            }
            _ => cx.emit(UpdateEvent::Closed),
        }
    }

    fn show_again(&mut self, cx: &mut Context<Self>) {
        self.is_hidden = false;
        cx.notify();
    }

    fn text(&self) -> String {
        match &self.step {
            Step::Looking => "Looking for updates…".into(),
            Step::Newest => format!("{NAME} is up to date"),
            Step::Found(offer) => format!("Update to {}", offer.version),
            Step::Fetching(_) => "Downloading update…".into(),
            Step::Ready(_) => "Restart to update".into(),
            Step::Starting(_) => "Restarting…".into(),
            Step::Failed(_) => "Update failed".into(),
        }
    }

    fn details(&self) -> String {
        match &self.step {
            Step::Looking => self.text(),
            Step::Newest => format!("{NAME} {VERSION} is the newest version."),
            Step::Found(offer) => {
                format!("Download {NAME} {}", offer.version)
            }
            Step::Fetching(offer) => {
                let received = self.download.received.load(Ordering::Relaxed);
                let (received, all) = (megabytes(received), megabytes(offer.file.size));
                format!("{NAME} {}: {received} of {all}", offer.version)
            }
            Step::Ready(version) => format!("Save everything and start {NAME} {version}"),
            Step::Starting(version) => format!("Starting {NAME} {version}…"),
            Step::Failed(problem) => format!("{problem} {OPEN_PAGE}"),
        }
    }

    fn closing_word(&self) -> Option<&'static str> {
        match self.step {
            Step::Looking | Step::Fetching(_) => Some("Cancel"),
            Step::Found(_) | Step::Ready(_) => Some("Later"),
            Step::Newest | Step::Failed(_) => Some("Close"),
            Step::Starting(_) => None,
        }
    }

    fn can_act(&self) -> bool {
        matches!(self.step, Step::Found(_) | Step::Ready(_) | Step::Failed(_))
    }

    fn sign(&self, cx: &App) -> AnyElement {
        let theme = Theme::of(cx);
        let ring = || {
            ProgressCircle::new("update-progress")
                .flex_none()
                .size(px(RING))
                .color(theme.text)
        };
        let shown = |name, color| icon(name, ICON, color).into_any_element();
        match &self.step {
            Step::Looking | Step::Starting(_) => ring()
                .loading(true)
                .accessibility_label(self.text())
                .into_any_element(),
            Step::Fetching(offer) => {
                let received = self.download.received.load(Ordering::Relaxed);
                let part = received as f64 / offer.file.size.max(1) as f64;
                ring()
                    .value((part * 100.0) as f32)
                    .accessibility_label(self.details())
                    .into_any_element()
            }
            Step::Newest => shown("check", theme.text),
            Step::Found(_) | Step::Ready(_) => {
                brand_note(small_font_size(), theme.text).into_any_element()
            }
            Step::Failed(_) => shown("warning", theme.failed),
        }
    }

    fn action(&self, has_words: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = Theme::of(cx);
        let itself = cx.entity();
        let text = self.text();
        let selector = format!("update-{text}");
        let part = part("update-action", cx)
            .debug_selector(move || selector)
            .px(px(6.0))
            .gap(space(6.0))
            .child(self.sign(cx))
            .when(has_words, |part| part.child(text.clone()))
            .tooltip(move |window, cx| {
                let itself = itself.clone();
                Tooltip::element(move |_, cx| itself.read(cx).details()).build(window, cx)
            });
        if !self.can_act() {
            return part;
        }
        part.role(Role::Button)
            .aria_label(format!("{text}. {}", self.details()))
            .track_focus(&self.action.clone().tab_stop(true))
            .hover(|style| style.bg(theme.hover))
            .active(|style| style.bg(theme.pressed))
            .on_click(cx.listener(|notice, _, _, cx| notice.act(cx)))
    }

    fn cross(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let word = self.closing_word()?;
        let theme = Theme::of(cx);
        let cross = part("update-close", cx)
            .debug_selector(|| "update-close".into())
            .role(Role::Button)
            .aria_label(word)
            .track_focus(&self.cross.clone().tab_stop(true))
            .px(px(5.0))
            .hover(|style| style.bg(theme.hover))
            .active(|style| style.bg(theme.pressed))
            .child(icon("windowClose", CROSS, theme.muted))
            .tooltip(move |window, cx| Tooltip::new(word).build(window, cx))
            .on_click(cx.listener(|notice, _, _, cx| notice.close(cx)));
        Some(cross)
    }
}

fn part(id: &'static str, cx: &App) -> Stateful<Div> {
    let theme = Theme::of(cx);
    div()
        .id(id)
        .h_full()
        .flex()
        .flex_none()
        .items_center()
        .whitespace_nowrap()
        .rounded(theme.radius)
        .border_1()
        .border_color(transparent_black())
        .focus(|style| style.border_color(theme.accent))
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
}

fn megabytes(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / BYTES_PER_MEGABYTE)
}

impl Focusable for UpdateNotice {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        if self.can_act() {
            self.action.clone()
        } else {
            self.cross.clone()
        }
    }
}

impl Render for UpdateNotice {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.is_hidden {
            return div().into_any_element();
        }
        let theme = Theme::of(cx);
        let has_words = in_units(room_in(window).width) >= ROOM_FOR_WORDS;
        div()
            .id("update-notice")
            .debug_selector(|| "update-notice".into())
            .key_context(KEYS)
            .role(Role::Status)
            .aria_label(self.text())
            .a11y_synthetic_children(|tree| tree.parent_node().set_live(Live::Polite))
            .track_focus(&self.container)
            .on_action(cx.listener(|notice, _: &Dismiss, _, cx| notice.close(cx)))
            .occlude()
            .flex()
            .flex_none()
            .h(px(row_height(HEIGHT)))
            .mr(px(8.0))
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.control)
            .text_size(small_font_size())
            .text_color(theme.text)
            .child(self.action(has_words, cx))
            .children(self.cross(cx))
            .into_any_element()
    }
}

pub struct RestartCover {
    has_failed: bool,
    container: FocusHandle,
    buttons: [FocusHandle; 2],
}

pub struct Uncovered;

impl EventEmitter<Uncovered> for RestartCover {}

impl RestartCover {
    fn new(cx: &mut Context<Self>) -> Self {
        Self {
            has_failed: false,
            container: cx.focus_handle(),
            buttons: [cx.focus_handle(), cx.focus_handle()],
        }
    }

    fn warning(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let [first, second] = &self.buttons;
        let close = button("close", "Close", first, cx)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(Uncovered)));
        let page =
            button("page", OPEN_PAGE, second, cx).on_click(|_, _, cx| cx.open_url(RELEASES_PAGE));
        frame(WARNING_WIDTH, cx)
            .p(px(AROUND))
            .role(Role::Alert)
            .aria_label(NOT_STARTED)
            .debug_selector(|| "not-started".into())
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(Uncovered)))
            .child(SharedString::from(NOT_STARTED))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(space(8.0))
                    .child(close)
                    .child(page),
            )
    }
}

impl Focusable for RestartCover {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        if self.has_failed {
            self.buttons[0].clone()
        } else {
            self.container.clone()
        }
    }
}

impl Render for RestartCover {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .absolute()
            .inset_0()
            .occlude()
            .track_focus(&self.container)
            .flex()
            .items_end()
            .pl(px(FROM_EDGE))
            .pb(px(ABOVE_THE_STATUS))
            .when(self.has_failed, |cover| cover.child(self.warning(cx)))
    }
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
        let shown = self.updating.as_ref().map(Updating::notice);
        if let Some(notice) = shown.filter(|notice| !notice.read(cx).is_newest()) {
            notice.update(cx, UpdateNotice::show_again);
            window.focus(&notice.focus_handle(cx), cx);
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
            UpdateEvent::Began => main.settle_focus(window, cx),
            UpdateEvent::Failed(problem) => main.tell_of_update(problem.clone(), cx),
            UpdateEvent::Restart => main.finish_for_update(window, cx),
            UpdateEvent::Hidden => main.leave_updating(window, cx),
            UpdateEvent::Closed => main.end_updating(window, cx),
        });
        if let Step::Failed(problem) = &notice.read(cx).step {
            self.tell_of_update(problem.clone(), cx);
        }
        self.updating = Some(Updating {
            notice,
            _answer: answer,
        });
        cx.notify();
    }

    fn tell_of_update(&self, problem: String, cx: &mut Context<Self>) {
        self.messages.update(cx, |bar, cx| bar.show(problem, cx));
    }

    fn leave_updating(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let notice = self.updating.as_ref().map(Updating::notice);
        let container = notice.map(|notice| notice.read(cx).container.clone());
        if container.is_some_and(|container| container.contains_focused(window, cx)) {
            self.settle_focus(window, cx);
        }
        cx.notify();
    }

    fn end_updating(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_updating(window, cx);
        self.updating = None;
    }

    fn finish_for_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(updating) = self.updating.as_ref().filter(|_| !self.has_dialog()) else {
            return;
        };
        let Step::Ready(version) = &updating.notice.read(cx).step else {
            return;
        };
        let version = version.clone();
        self.accept_typed_settings(window, cx);
        let project = self.project().read(cx);
        let chapter = project.current();
        let chapter = chapter.map(|chapter| chapter.read(cx).path().to_owned());
        let open = chapter.or_else(|| project.folder().map(ToOwned::to_owned));
        self.restart = Some(Restart { version, open });
        let itself = self.project().entity_id();
        OpenProjects::finish_others(itself, cx);
        cx.spawn_in(window, async move |main, cx| {
            loop {
                let is_alone = cx.update(|_, cx| OpenProjects::others(itself, cx).is_empty())?;
                if is_alone {
                    break;
                }
                cx.background_executor().timer(BETWEEN_LOOKS).await;
            }
            main.update_in(cx, |main, window, cx| {
                if main.restart.is_some() {
                    let project = main.project().clone();
                    project.update(cx, |project, cx| project.finish(window, cx));
                }
            })
        })
        .detach();
    }

    pub(super) fn restart_updated(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((restart, updates)) = self.restart.take().zip(updates(cx)) else {
            return false;
        };
        if let Some(updating) = &self.updating {
            let step = Step::Starting(restart.version);
            updating
                .notice
                .update(cx, |notice, cx| notice.go_to(step, cx));
        }
        let cover = cx.new(RestartCover::new);
        let shown = cover.clone();
        let answer = cx.subscribe_in(&cover, window, |main, _, _: &Uncovered, window, _| {
            main.leave(window);
        });
        self.drop_dialog();
        self.ask(Question::Update(cover), answer, window, cx);
        let restarting =
            cx.background_spawn(async move { updates.restart(restart.open.as_deref()) });
        cx.spawn_in(window, async move |main, cx| {
            let restarted: Result<_, UpdateError> = restarting.await;
            let _ = main.update_in(cx, |main, window, cx| match restarted {
                Ok(_) => main.leave(window),
                Err(_) => {
                    main.updating = None;
                    shown.update(cx, |cover, cx| {
                        cover.has_failed = true;
                        cx.notify();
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
