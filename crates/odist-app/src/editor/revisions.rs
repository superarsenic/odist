use super::aids::Aids;
use super::notice::Notice;
use super::page::Page;
use super::paste_bar::corner_beside;
use super::view::EditorView;
use crate::theme::{RADIUS, SMALL_FONT_SIZE, Theme};
use gpui::{
    AnyElement, Bounds, Context, InteractiveElement, IntoElement, MouseButton, ParentElement,
    Pixels, Role, StatefulInteractiveElement, Styled, Window, div, px, size,
};
use gpui_component::tooltip::Tooltip;
use odist_core::edit::{RevisedPart, RevisedPlace, RevisionError, revised_parts};
use odist_core::{Id, Selection};
use odist_scene::Rectangle;
use std::rc::Rc;

const DOT: f32 = 9.0;
const BETWEEN_DOTS: f32 = 5.0;
const MOST_DOTS: usize = 6;
const COUNT_WIDTH: f32 = 22.0;
const LINE: f32 = 2.0;
const AROUND: f32 = 4.0;
const FROM_TEXT: f32 = 12.0;
const ADD_SIZE: f32 = 26.0;
const UNDERLINE_OPACITY: f32 = 0.55;

pub struct RevisionsWanted(pub Id);

#[derive(Default)]
pub(super) struct Revised {
    seen: Option<u64>,
    parts: Rc<[RevisedPart]>,
}

impl Revised {
    fn parts_of(&mut self, page: &Page) -> Rc<[RevisedPart]> {
        if self.seen != Some(page.revision()) {
            self.seen = Some(page.revision());
            self.parts = revised_parts(page.document()).into();
        }
        self.parts.clone()
    }
}

struct Marked {
    lines: Vec<Bounds<Pixels>>,
    left: Pixels,
}

impl EditorView {
    pub fn create_revision(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.change(window, cx, Page::create_revision);
    }

    pub fn tell_of_revisions(&self, error: RevisionError, cx: &mut Context<Self>) {
        cx.emit(Notice::Revision(error));
    }

    pub(super) fn revision_marks(
        &mut self,
        has_paste_bar: bool,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        if !Aids::of(cx).shows_revisions {
            return Vec::new();
        }
        let parts = self.revised.parts_of(&self.page);
        let mut shown = Vec::new();
        for (index, part) in parts.iter().enumerate() {
            let Some(marked) = self.marked(part) else {
                continue;
            };
            if matches!(part.place, RevisedPlace::Text { .. }) {
                shown.extend(marked.lines.iter().map(|line| underline(*line, cx)));
            }
            shown.extend(mark(index, part, &marked, cx));
        }
        if !has_paste_bar {
            shown.extend(self.add_button(cx));
        }
        shown
    }

    fn marked(&mut self, part: &RevisedPart) -> Option<Marked> {
        let (anchor, caret) = part.place.range(self.page.document())?;
        let selection = Selection { anchor, caret };
        let mut areas = self.page.layout().selection_rectangles(selection);
        if areas.is_empty() {
            areas.extend(self.page.layout_mut().caret_rectangle(anchor));
        }
        let corner = self.area().origin;
        let in_view = |area: Rectangle| {
            let area = self.in_window(area);
            Bounds::new(area.origin - corner, area.size)
        };
        let lines: Vec<Bounds<Pixels>> = areas.into_iter().map(in_view).collect();
        let is_seen =
            |line: &Bounds<Pixels>| line.bottom() > px(0.0) && line.top() < self.area().size.height;
        if !lines.iter().any(is_seen) {
            return None;
        }
        let text_width = self.page.paper().map_or_else(
            || self.sight.column_width(),
            |paper| paper.width - paper.margin_left - paper.margin_right,
        );
        let edge = in_view(Rectangle::new(text_width, 0.0, 0.0, 0.0)).left() + px(FROM_TEXT);
        let covered = px(self.covered().right);
        let furthest = self.area().size.width - covered - width_of(part) - px(AROUND);
        Some(Marked {
            lines,
            left: edge.min(furthest),
        })
    }

    fn add_button(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.page.selection().is_empty() || self.drag.is_some() {
            return None;
        }
        let caret = self.shown_caret()?;
        let caret = self.in_window(caret);
        let own = size(px(ADD_SIZE), px(ADD_SIZE));
        let corner = corner_beside(own, caret, self.area(), self.covered(), false)?;
        let theme = Theme::of(cx);
        let button = div()
            .id("create-revision")
            .debug_selector(|| "create-revision".into())
            .role(Role::Button)
            .aria_label("Create a revision")
            .absolute()
            .left(corner.x)
            .top(corner.y)
            .size(px(ADD_SIZE))
            .flex()
            .items_center()
            .justify_center()
            .occlude()
            .cursor_pointer()
            .rounded(RADIUS)
            .border_1()
            .border_color(theme.border)
            .bg(theme.surface)
            .text_color(theme.text)
            .hover(|style| style.bg(theme.hover))
            .child("+")
            .tooltip(|window, cx| Tooltip::new("Create a revision").build(window, cx))
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_click(cx.listener(|view, _, window, cx| view.create_revision(window, cx)));
        Some(button.into_any_element())
    }
}

fn width_of(part: &RevisedPart) -> Pixels {
    let count = part.revisions.len();
    let dots = count.min(MOST_DOTS) as f32;
    let number = if count > MOST_DOTS { COUNT_WIDTH } else { 0.0 };
    px(dots * DOT + (dots - 1.0) * BETWEEN_DOTS + number + 2.0 * AROUND)
}

fn underline(line: Bounds<Pixels>, cx: &Context<EditorView>) -> AnyElement {
    div()
        .absolute()
        .left(line.left())
        .top(line.bottom() - px(LINE))
        .w(line.size.width)
        .h(px(LINE))
        .bg(Theme::of(cx).accent.opacity(UNDERLINE_OPACITY))
        .into_any_element()
}

fn mark(
    index: usize,
    part: &RevisedPart,
    marked: &Marked,
    cx: &mut Context<EditorView>,
) -> Option<AnyElement> {
    let theme = Theme::of(cx);
    let first = marked.lines.first()?;
    let bottom = marked
        .lines
        .iter()
        .map(Bounds::bottom)
        .reduce(Pixels::max)?;
    let row_height = px(DOT + 2.0 * AROUND);
    let top = first.top() + (first.size.height - row_height).max(px(0.0)) / 2.0;
    let count = part.revisions.len();
    let shown = part.revisions.iter().position(|one| one.id == part.shown);
    let name = shown.and_then(|shown| part.revisions.get(shown));
    let name = name.map_or_else(String::new, |revision| revision.name.clone());
    let label = format!("{name}, one of {count} revisions");
    let hidden_by_dots = shown.filter(|shown| *shown >= MOST_DOTS);
    let dots = (0..count.min(MOST_DOTS)).map(|dot| {
        let is_last = dot + 1 == MOST_DOTS;
        let is_shown = shown == Some(dot) || (is_last && hidden_by_dots.is_some());
        div()
            .flex_none()
            .size(px(DOT))
            .rounded(px(DOT))
            .border_2()
            .border_color(theme.accent)
            .bg(if is_shown {
                theme.accent
            } else {
                theme.surface
            })
    });
    let branch = div()
        .absolute()
        .left(px(AROUND))
        .right(px(AROUND))
        .top(px(AROUND + (DOT - LINE) / 2.0))
        .h(px(LINE))
        .bg(theme.accent);
    let row = div()
        .relative()
        .h(row_height)
        .px(px(AROUND))
        .flex()
        .items_center()
        .gap(px(BETWEEN_DOTS))
        .child(branch)
        .children(dots)
        .children((count > MOST_DOTS).then(|| {
            let number = div().bg(theme.surface).text_size(SMALL_FONT_SIZE);
            number.child(count.to_string())
        }));
    let trunk = (bottom - top - row_height).max(px(0.0));
    let trunk = div()
        .ml(px(AROUND + (DOT - LINE) / 2.0))
        .w(px(LINE))
        .h(trunk)
        .bg(theme.accent);
    let wanted = part.id;
    let tip = name.clone();
    let mark = div()
        .id(("revisions", index))
        .debug_selector(move || format!("revisions-{}", index + 1))
        .role(Role::Button)
        .aria_label(label)
        .absolute()
        .left(marked.left)
        .top(top)
        .w(width_of(part))
        .flex()
        .flex_col()
        .occlude()
        .cursor_pointer()
        .rounded(RADIUS)
        .text_color(theme.text)
        .hover(|style| style.bg(theme.accent_soft))
        .child(row)
        .child(trunk)
        .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
        .on_click(cx.listener(move |_, _, _, cx| cx.emit(RevisionsWanted(wanted))));
    Some(mark.into_any_element())
}
