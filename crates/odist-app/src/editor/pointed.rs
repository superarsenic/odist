use super::links::LinkEvent;
use super::view::EditorView;
use gpui::{Bounds, Context, CursorStyle, MouseDownEvent, MouseMoveEvent, Pixels, Window};
use odist_core::{Id, edit};
use odist_scene::{Point, Rectangle};
use odist_workspace::ProjectPlace;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Link(Arc<str>),
    FootnoteMark { note: Id, text: String },
    FootnoteNumber(Id),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pointed {
    pub target: Target,
    pub place: Bounds<Pixels>,
}

impl EditorView {
    fn target_at(&mut self, point: Point) -> Option<(Target, Rectangle)> {
        self.mark_at(point)
            .or_else(|| self.note_number_at(point))
            .or_else(|| self.contents_entry_at(point))
            .or_else(|| self.link_at(point))
    }

    fn contents_entry_at(&mut self, point: Point) -> Option<(Target, Rectangle)> {
        let (heading, area) = self.page.layout_mut().contents_entry_at(point)?;
        let place = ProjectPlace {
            document: self.page.document().id(),
            paragraph: Some(heading),
        };
        Some((Target::Link(place.to_string().into()), area))
    }

    fn mark_at(&mut self, point: Point) -> Option<(Target, Rectangle)> {
        let note = self.page.layout_mut().footnote_mark_at(point)?;
        let mark = self.page.mark_of(note)?;
        let area = self.page.layout_mut().footnote_mark_area(mark)?;
        let text = self.page.text_of_note(note);
        Some((Target::FootnoteMark { note, text }, area))
    }

    fn note_number_at(&mut self, point: Point) -> Option<(Target, Rectangle)> {
        let note = self.page.layout_mut().footnote_number_at(point)?;
        let first = self.page.document().first_block_within(note)?.id;
        let area = self.page.layout_mut().footnote_number_area(first)?;
        Some((Target::FootnoteNumber(note), area))
    }

    fn link_at(&mut self, point: Point) -> Option<(Target, Rectangle)> {
        let (position, area) = self.page.layout_mut().character_at(point)?;
        let link = edit::link_at(self.page.document(), position)?;
        (position.offset < link.to).then_some((Target::Link(link.address), area))
    }

    pub(super) fn press_note_number(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let place = self.on_page(event.position);
        let Some((Target::FootnoteNumber(note), _)) = self.note_number_at(place) else {
            return false;
        };
        self.accept_composition(window, cx);
        self.with_page(window, cx, |page| page.leave_footnote(note));
        true
    }

    pub(super) fn follow_target_at(
        &mut self,
        position: gpui::Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let place = self.on_page(position);
        let Some((target, _)) = self.target_at(place) else {
            return false;
        };
        self.point_at(None, cx);
        if let Target::Link(address) = target {
            cx.emit(LinkEvent::Open(address));
            return true;
        }
        self.accept_composition(window, cx);
        self.with_page(window, cx, |page| match target {
            Target::FootnoteMark { note, .. } => page.enter_footnote(note),
            Target::FootnoteNumber(note) => page.leave_footnote(note),
            Target::Link(_) => {}
        });
        true
    }

    pub(super) fn see_target_below(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let is_free = event.pressed_button.is_none() && self.is_over_text(event.position);
        let place = self.on_page(event.position);
        let found = is_free.then(|| self.target_at(place)).flatten();
        let pointed = found.map(|(target, area)| Pointed {
            target,
            place: self.in_window(area),
        });
        self.point_at(pointed, cx);
    }

    pub(super) fn point_at(&mut self, pointed: Option<Pointed>, cx: &mut Context<Self>) {
        let target = pointed.as_ref().map(|pointed| &pointed.target);
        if target != self.target_below_mouse.as_ref() {
            self.target_below_mouse = target.cloned();
            cx.emit(LinkEvent::PointedAt(pointed));
            cx.notify();
        }
    }

    pub(super) fn cursor_over_target(&self, may_follow: bool) -> Option<CursorStyle> {
        let is_followed = match self.target_below_mouse.as_ref()? {
            Target::FootnoteNumber(_) => true,
            Target::Link(_) | Target::FootnoteMark { .. } => may_follow,
        };
        is_followed.then_some(CursorStyle::PointingHand)
    }
}
