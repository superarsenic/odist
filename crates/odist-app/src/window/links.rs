use super::commands::WindowCommand;
use super::main_window::MainWindow;
use super::palette_entries::{Links, Offered};
use crate::editor::LinkEvent;
use crate::files::Outlines;
use gpui::{App, AppContext, Context, Task, Window};
use odist_interchange::external;
use odist_workspace::ProjectPlace;
use std::sync::Arc;

const CANNOT_OPEN: &str = "Odist opens only web and email addresses and places in the project.";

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
            LinkEvent::PointedAt(pointed) => self.point_at(pointed.clone(), cx),
            LinkEvent::ChooseHeading => {
                self.run_in_window(WindowCommand::ShowHeadings, window, cx);
            }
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
}
