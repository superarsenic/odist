use super::main_window::MainWindow;
use crate::editor::EditorView;
use gpui::{App, Context, Entity, Window};
use odist_core::{Document, Id, Position, Selection};
use odist_vim::Direction;
use std::path::{Path, PathBuf};

const MOST_STOPS: usize = 100;
const SAME_PLACE: u32 = 80;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stop {
    pub document: Id,
    pub position: Position,
}

impl Stop {
    fn is_near(self, other: Self) -> bool {
        let (one, two) = (self.position, other.position);
        let distance = one.offset.0.abs_diff(two.offset.0);
        self.document == other.document && one.node == two.node && distance < SAME_PLACE
    }

    fn exists_beside(self, document: &Document) -> bool {
        self.document != document.id() || document.node(self.position.node).is_some()
    }
}

#[derive(Debug, Default)]
pub struct Trail {
    older: Vec<Stop>,
    newer: Vec<Stop>,
    awaited: Option<Id>,
    folder: Option<PathBuf>,
}

impl Trail {
    pub fn leave(&mut self, stop: Stop) {
        self.newer.clear();
        self.older.retain(|older| !older.is_near(stop));
        self.older.push(stop);
        if self.older.len() > MOST_STOPS {
            self.older.remove(0);
        }
    }

    fn arrive(&mut self, document: Option<Id>, former: Stop) {
        let is_awaited = self.awaited.take();
        if is_awaited.is_none() || is_awaited != document {
            self.leave(former);
        }
    }

    pub fn enter(&mut self, folder: Option<&Path>) {
        if self.folder.as_deref() != folder {
            *self = Self {
                folder: folder.map(Path::to_owned),
                ..Self::default()
            };
        }
    }

    const fn stops(&self, direction: Direction) -> &Vec<Stop> {
        match direction {
            Direction::Backward => &self.older,
            Direction::Forward => &self.newer,
        }
    }

    fn can_step(&self, direction: Direction, here: Stop, document: &Document) -> bool {
        let mut stops = self.stops(direction).iter();
        stops.any(|stop| !stop.is_near(here) && stop.exists_beside(document))
    }

    fn step(
        &mut self,
        direction: Direction,
        count: u32,
        here: Stop,
        document: &Document,
    ) -> Option<Stop> {
        let (from, to) = match direction {
            Direction::Backward => (&mut self.older, &mut self.newer),
            Direction::Forward => (&mut self.newer, &mut self.older),
        };
        let mut reached = None;
        for _ in 0..count {
            let before = reached.unwrap_or(here);
            let next = loop {
                match from.pop() {
                    Some(stop) if stop.is_near(before) || !stop.exists_beside(document) => {}
                    other => break other,
                }
            };
            let Some(next) = next else {
                break;
            };
            to.push(before);
            reached = Some(next);
        }
        reached
    }
}

impl MainWindow {
    fn stop_in(view: &Entity<EditorView>, cx: &App) -> Stop {
        let page = view.read(cx).page();
        Stop {
            document: page.document().id(),
            position: page.selection().caret,
        }
    }

    pub(super) fn leave_this_place(&mut self, cx: &App) {
        if let Some(view) = self.view(cx) {
            let here = Self::stop_in(&view, cx);
            self.trail.leave(here);
        }
    }

    pub(super) fn trail_leaves(&mut self, former: &Entity<EditorView>, cx: &App) {
        let document = self
            .view(cx)
            .map(|view| view.read(cx).page().document().id());
        let left = Self::stop_in(former, cx);
        if document != Some(left.document) {
            self.trail.arrive(document, left);
        }
    }

    pub(super) fn can_step_through_places(&self, direction: Direction, cx: &App) -> bool {
        let view = self.view(cx).filter(|_| !self.is_start_shown(cx));
        view.is_some_and(|view| {
            let here = Self::stop_in(&view, cx);
            let document = view.read(cx).page().document();
            self.trail.can_step(direction, here, document)
        })
    }

    pub(super) fn next_place(
        &mut self,
        direction: Direction,
        count: u32,
        cx: &App,
    ) -> Option<Stop> {
        let view = self.view(cx)?;
        let here = Self::stop_in(&view, cx);
        let document = view.read(cx).page().document();
        self.trail.step(direction, count, here, document)
    }

    pub(super) fn step_through_places(
        &mut self,
        direction: Direction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(stop) = self.next_place(direction, 1, cx) {
            self.go_to_stop(stop, window, cx);
        }
    }

    pub(super) fn go_to_stop(&mut self, stop: Stop, window: &mut Window, cx: &mut Context<Self>) {
        let view = self.view(cx);
        let view = view.filter(|view| view.read(cx).page().document().id() == stop.document);
        if let Some(view) = view {
            view.update(cx, |view, cx| {
                view.with_page(window, cx, |page| {
                    let is_whole = page.document().holds_position(stop.position);
                    let start = Position::new(stop.position.node, 0);
                    page.select(Selection::at(if is_whole { stop.position } else { start }));
                });
            });
            return;
        }
        self.trail.awaited = Some(stop.document);
        self.project().update(cx, |project, cx| {
            project.open_position(stop.document, Some(stop.position), window, cx);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{MOST_STOPS, Stop, Trail};
    use odist_core::{Document, Id, Position};
    use odist_vim::Direction::{Backward, Forward};

    fn stops(count: usize) -> Vec<Stop> {
        let stop = |_| Stop {
            document: Id::generate(),
            position: Position::new(Id::generate(), 0),
        };
        (0..count).map(stop).collect()
    }

    #[test]
    fn the_way_back_and_forward_is_the_same() {
        let nothing = Document::empty(Id::generate());
        let all = stops(3);
        let mut trail = Trail::default();
        trail.leave(all[0]);
        trail.leave(all[1]);
        let mut step = |direction, here| trail.step(direction, 1, here, &nothing);
        assert_eq!(step(Backward, all[2]), Some(all[1]));
        assert_eq!(step(Backward, all[1]), Some(all[0]));
        assert_eq!(step(Backward, all[0]), None);
        assert_eq!(step(Forward, all[0]), Some(all[1]));
        assert_eq!(step(Forward, all[1]), Some(all[2]));
        assert_eq!(step(Forward, all[2]), None);
    }

    #[test]
    fn a_new_way_forgets_the_old_one_and_only_the_newest_stops_are_kept() {
        let nothing = Document::empty(Id::generate());
        let all = stops(MOST_STOPS + 5);
        let mut trail = Trail::default();
        trail.leave(all[0]);
        assert_eq!(trail.step(Backward, 1, all[1], &nothing), Some(all[0]));
        assert!(trail.can_step(Forward, all[0], &nothing));
        trail.leave(all[0]);
        assert!(!trail.can_step(Forward, all[2], &nothing));
        for stop in &all {
            trail.leave(*stop);
        }
        let here = stops(1)[0];
        assert_eq!(trail.step(Backward, 1000, here, &nothing), Some(all[5]));
    }

    #[test]
    fn a_place_left_twice_in_the_same_words_is_one_stop() {
        let nothing = Document::empty(Id::generate());
        let one = stops(1)[0];
        let near = Stop {
            position: Position::new(one.position.node, 5),
            ..one
        };
        let mut trail = Trail::default();
        trail.leave(one);
        trail.leave(near);
        assert!(!trail.can_step(Backward, one, &nothing));
        assert_eq!(trail.step(Backward, 1, one, &nothing), None);
    }
}
