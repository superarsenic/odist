use super::main_window::MainWindow;
use super::palette_entries::{Links, Offered};
use crate::editor::{LinkEvent, PointedLink};
use crate::files::Outlines;
use crate::theme::{RADIUS, SMALL_FONT_SIZE, Theme};
use gpui::{
    Anchor, App, AppContext, Bounds, Context, InteractiveElement, IntoElement, ParentElement,
    Pixels, Role, SharedString, StatefulInteractiveElement, Styled, Task, Window, anchored,
    deferred, div, point, px,
};
use scribe_interchange::external;
use scribe_workspace::ProjectPlace;
use std::sync::Arc;
use std::time::Duration;

const SHOWN_AFTER: Duration = Duration::from_millis(500);
const WIDEST_TIP: f32 = 420.0;
const ABOVE_TEXT: f32 = 4.0;
const FROM_THE_EDGES: f32 = 8.0;
const CANNOT_OPEN: &str = "scribe opens only web and email addresses and places in the project.";

#[derive(Default)]
pub struct LinkTip {
    shown: Option<(SharedString, Bounds<Pixels>)>,
    waiting: Option<Task<()>>,
}

impl MainWindow {
    pub(super) fn hear_of_link(
        &mut self,
        event: &LinkEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            LinkEvent::Edit => self.offer_links(window, cx),
            LinkEvent::Open(address) => self.open_link(address, window, cx),
            LinkEvent::PointedAt(link) => self.point_at_link(link.clone(), cx),
        }
    }

    fn offer_links(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.view(cx).filter(|_| !self.has_dialog()) else {
            return;
        };
        let current = view.read(cx).page().link().map(|link| link.address);
        let Outlines { open, closed } = self.project().read(cx).outlines(cx);
        let mut links = Links::from(current);
        links.add(&open);
        let query = links.shown_address().unwrap_or_default();
        self.open_palette(Offered::linking(links.clone()), &query, window, cx);
        let Some(palette) = self.palette().cloned() else {
            return;
        };
        palette.update(cx, |palette, cx| palette.select_query(window, cx));
        cx.spawn(async move |_, cx| {
            links.add(&closed.await);
            palette.update(cx, |palette, cx| palette.offer(Offered::linking(links), cx));
        })
        .detach();
    }

    pub(super) fn link_to(
        &self,
        address: &str,
        title: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(view) = self.view(cx) {
            view.update(cx, |view, cx| view.link_to(address, title, window, cx));
        }
    }

    fn open_link(&mut self, address: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(place) = ProjectPlace::of_link(address) {
            self.remember_place(window, cx);
            self.project()
                .update(cx, |project, cx| project.open_place(place, window, cx));
        } else if let Some(address) = external(address) {
            cx.open_url(&address);
        } else {
            self.messages
                .update(cx, |bar, cx| bar.show(CANNOT_OPEN, cx));
        }
    }

    pub fn description_of_link(&self, address: &Arc<str>, cx: &App) -> Task<String> {
        let Some(place) = ProjectPlace::of_link(address) else {
            return Task::ready(address.to_string());
        };
        let finding = self.project().read(cx).outline_of(place.document, cx);
        cx.background_spawn(async move {
            match finding.await {
                Some(outline) => outline.name_of(place.paragraph),
                None => "This chapter is no longer in the project".to_owned(),
            }
        })
    }

    pub(super) fn point_at_link(&mut self, link: Option<PointedLink>, cx: &mut Context<Self>) {
        self.link_tip = LinkTip::default();
        cx.notify();
        let Some(PointedLink { address, place }) = link else {
            return;
        };
        let describing = self.description_of_link(&address, cx);
        self.link_tip.waiting = Some(cx.spawn(async move |main, cx| {
            cx.background_executor().timer(SHOWN_AFTER).await;
            let description = describing.await;
            let _ = main.update(cx, |main, cx| {
                main.link_tip.shown = Some((description.into(), place));
                cx.notify();
            });
        }));
    }

    pub fn shown_link_tip(&self) -> Option<&SharedString> {
        self.link_tip.shown.as_ref().map(|(text, _)| text)
    }

    pub(super) fn link_tip(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let (text, place) = self.link_tip.shown.clone()?;
        let theme = Theme::of(cx);
        let tip = div()
            .id("link-tip")
            .debug_selector(|| "link-tip".into())
            .role(Role::Tooltip)
            .aria_label(text.clone())
            .max_w(px(WIDEST_TIP))
            .px(px(8.0))
            .py(px(4.0))
            .rounded(RADIUS)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popup)
            .text_size(SMALL_FONT_SIZE)
            .text_color(theme.text)
            .child(div().truncate().child(text))
            .child("Ctrl+click to open");
        let popup = anchored()
            .anchor(Anchor::BottomLeft)
            .position(point(place.left(), place.top() - px(ABOVE_TEXT)))
            .snap_to_window_with_margin(px(FROM_THE_EDGES))
            .child(tip);
        Some(deferred(popup))
    }
}
