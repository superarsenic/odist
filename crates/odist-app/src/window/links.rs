use super::main_window::MainWindow;
use super::palette_entries::{Choice, Entry, Links, Offered, Pick, PickSearch};
use crate::editor::LinkEvent;
use crate::files::Outlines;
use gpui::{App, AppContext, Context, Task, Window};
use odist_core::edit::contents_at;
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
            LinkEvent::ChooseHeading => self.offer_listed_headings(window, cx),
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

    fn offer_listed_headings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.view(cx).filter(|_| !self.has_dialog()) else {
            return;
        };
        let page = view.read(cx).page();
        let Some(contents) = contents_at(page.document(), page.selection()) else {
            return;
        };
        let headings = page.layout().listed_headings(contents).into_iter();
        let entries = headings.map(|heading| {
            let place = ProjectPlace {
                document: heading.document,
                paragraph: Some(heading.heading),
            };
            Entry {
                indent: heading.level - 1,
                ..Entry::new(heading.title, Choice::Listed(place))
            }
        });
        let pick = Pick {
            search: PickSearch::Letters,
            title: "Go to listed heading".into(),
            nothing_found: "No headings match",
            entries: entries.collect(),
        };
        self.open_palette(Offered::picking(pick), "", window, cx);
    }

    pub(super) fn go_to_place(
        &mut self,
        place: ProjectPlace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.remember_place(window, cx);
        self.project()
            .update(cx, |project, cx| project.open_place(place, window, cx));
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
            self.go_to_place(place, window, cx);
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
