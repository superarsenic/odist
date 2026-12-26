use super::chapter::{Chapter, ShownIn};
use super::project::Project;
use crate::editor::EditorView;
use gpui::{App, Context, Entity, Window};
use scribe_workspace::{Direction, PaneId, Panes, Resize, SplitDirection};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplitCommand {
    Split(SplitDirection),
    Next,
    Previous,
    Focus(Direction),
    Resize(Resize),
    Equalize,
    Close,
    CloseOthers,
}

impl SplitCommand {
    pub const fn stays_in_split(self) -> bool {
        matches!(self, Self::Resize(_) | Self::Equalize)
    }
}

impl Project {
    pub fn panes(&self) -> &Panes {
        &self.panes
    }

    pub fn view_in(&self, pane: PaneId, cx: &App) -> Option<Entity<EditorView>> {
        let chapter = self.chapter_in(pane, cx)?;
        chapter.read(cx).view_in(pane).cloned()
    }

    fn chapter_in(&self, pane: PaneId, cx: &App) -> Option<Entity<Chapter>> {
        let place = self.panes.chapter_of(pane)?;
        self.chapter_at(&self.path_of(place)?, cx)
    }

    pub(super) fn arrange_views(&self, window: &mut Window, cx: &mut Context<Self>) {
        let panes = self.panes.all();
        let all: Vec<PaneId> = panes.iter().map(|pane| pane.id).collect();
        for open in &self.open {
            let place = self.place_of(open.chapter.read(cx).path());
            let with_this = panes
                .iter()
                .filter(|pane| pane.chapter.is_some() && pane.chapter == place.as_ref());
            let shown = ShownIn {
                all: all.clone(),
                with_this: with_this.map(|pane| pane.id).collect(),
                used: self.panes.active(),
            };
            open.chapter.update(cx, |chapter, cx| {
                chapter.appear_in(&shown, &self.fonts, window, cx);
            });
        }
    }

    pub(super) fn open_other_panes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let panes = self.panes.all().into_iter();
        let paths: Vec<PathBuf> = panes
            .filter(|pane| !pane.is_active)
            .filter_map(|pane| self.path_of(pane.chapter?))
            .collect();
        for path in paths {
            self.open_beside(path, window, cx);
        }
    }

    pub fn can_run_split(&self, command: SplitCommand) -> bool {
        match command {
            SplitCommand::Split(_) => self.current().is_some() && self.panes.can_split(),
            SplitCommand::Focus(direction) => self.panes.beside(direction).is_some(),
            SplitCommand::Resize(resize) => self.panes.can_resize(resize),
            _ => self.panes.is_divided(),
        }
    }

    pub fn run_split(
        &mut self,
        command: SplitCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_change = match command {
            SplitCommand::Split(direction) => self.panes.split(direction),
            SplitCommand::Next => self.panes.focus_next(),
            SplitCommand::Previous => self.panes.focus_previous(),
            SplitCommand::Focus(direction) => self.panes.focus(direction),
            SplitCommand::Close => self.panes.close(self.panes.active()),
            SplitCommand::CloseOthers => self.panes.close_others(),
            SplitCommand::Resize(resize) => {
                if self.panes.resize(resize) {
                    self.keep_view();
                    cx.notify();
                }
                false
            }
            SplitCommand::Equalize => {
                self.panes.equalize();
                self.keep_view();
                cx.notify();
                false
            }
        };
        if is_change {
            self.show_active_pane(window, cx);
        }
    }

    pub fn use_pane(&mut self, pane: PaneId, window: &mut Window, cx: &mut Context<Self>) {
        if self.panes.activate(pane) {
            self.show_active_pane(window, cx);
        }
    }

    pub fn close_pane(&mut self, pane: PaneId, window: &mut Window, cx: &mut Context<Self>) {
        if self.panes.close(pane) {
            self.show_active_pane(window, cx);
        }
    }

    pub fn move_divider(&mut self, divider: usize, position: f64, cx: &mut Context<Self>) {
        if self.panes.move_divider(divider, position) {
            cx.notify();
        }
    }

    pub fn finish_moving_divider(&self) {
        self.keep_view();
    }

    pub(super) fn show_active_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.keep_view();
        let chapter = self.chapter_in(self.panes.active(), cx);
        let place = self.panes.active_chapter().cloned();
        let is_loaded = chapter.is_some();
        self.show(chapter, window, cx);
        if let Some(place) = place.filter(|_| !is_loaded) {
            self.open_chapter(&place, window, cx);
        }
    }
}
