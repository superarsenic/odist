use super::aids::Aids;
use super::notice::Notice;
use super::page::Page;
use super::view::EditorView;
use crate::theme::px;
use crate::theme::{Theme, small_font_size};
use gpui::{
    AnyElement, App, Bounds, Context, Focusable, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Pixels, Role, StatefulInteractiveElement, Styled, Window, div, point,
    prelude::FluentBuilder, size,
};
use gpui_component::tooltip::Tooltip;
use odist_core::edit::{self, RevisedPart, RevisedPlace, RevisionError, revised_parts};
use odist_core::{Document, Id, Selection, Transaction};
use odist_scene::{Frame, Rectangle};
use std::rc::Rc;

const DOT: f32 = 9.0;
const BETWEEN_DOTS: f32 = 5.0;
const MOST_DOTS: usize = 6;
const COUNT_WIDTH: f32 = 22.0;
const LINE: f32 = 2.0;
const AROUND: f32 = 4.0;
const SHORTEST_TRUNK: f32 = 10.0;
const FROM_TEXT: f32 = 12.0;
const ADD_SIZE: f32 = 26.0;
const UNDERLINE_OPACITY: f32 = 0.55;
const TINT_OPACITY: f32 = 0.13;
const AROUND_BLOCK: f32 = 4.0;

pub struct RevisionsWanted(pub Id);

#[derive(Default)]
pub(super) struct Revised {
    seen: Option<u64>,
    parts: Rc<[RevisedPart]>,
    pointed: Option<Id>,
}

impl Revised {
    pub(super) fn forget_pointed(&mut self) {
        self.pointed = None;
    }

    fn parts_of(&mut self, page: &Page) -> Rc<[RevisedPart]> {
        if self.seen != Some(page.revision()) {
            self.seen = Some(page.revision());
            self.parts = revised_parts(page.document()).into();
        }
        self.parts.clone()
    }
}

fn joined_lines(lines: Vec<Rectangle>) -> Vec<Rectangle> {
    let mut joined: Vec<Rectangle> = Vec::new();
    for line in lines {
        let above = joined.last_mut().filter(|above| {
            let is_next = line.y >= above.y && line.y - above.bottom() <= line.height;
            is_next && line.x < above.right() && above.x < line.right()
        });
        match above {
            Some(above) => {
                let (left, top) = (above.x.min(line.x), above.y);
                let right = above.right().max(line.right());
                let bottom = above.bottom().max(line.bottom());
                *above = Rectangle::new(left, top, right - left, bottom - top);
            }
            None => joined.push(line),
        }
    }
    joined
}

fn with_room(area: Rectangle) -> Rectangle {
    Rectangle::new(
        area.x - AROUND_BLOCK,
        area.y,
        area.width + 2.0 * AROUND_BLOCK,
        area.height,
    )
}

struct Marked {
    lines: Vec<Bounds<Pixels>>,
    left: Pixels,
}

impl EditorView {
    pub fn create_revision(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.change(window, cx, Page::create_revision);
    }

    pub fn change_revisions(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&Document, Selection) -> Result<Transaction, RevisionError>,
    ) -> bool {
        self.accept_composition(window, cx);
        match change(self.page.document(), self.page.selection()) {
            Ok(edit) if edit.is_empty() => true,
            Ok(edit) => {
                self.commit(edit, window, cx);
                true
            }
            Err(error) => {
                cx.emit(Notice::Revision(error));
                false
            }
        }
    }

    pub fn show_version(&mut self, version: Id, window: &mut Window, cx: &mut Context<Self>) {
        self.change_revisions(window, cx, |document, selection| {
            edit::show_version(document, selection, version)
        });
    }

    pub fn go_to_revised_part(&mut self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        self.accept_composition(window, cx);
        let parts = revised_parts(self.page.document());
        let part = parts.iter().find(|part| part.id == id);
        let range = part.and_then(|part| part.place.range(self.page.document()));
        if let Some((start, _)) = range {
            self.change(window, cx, |page| {
                page.select(Selection::at(start));
                page.show_caret();
                Ok(())
            });
        }
        window.focus(&self.focus_handle(cx), cx);
    }

    pub fn go_to_block(&mut self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        self.accept_composition(window, cx);
        let first = self.page.document().first_block_within(id);
        if let Some(first) = first.map(|first| first.id) {
            self.change(window, cx, |page| {
                page.select(Selection::at(odist_core::Position::new(first, 0)));
                page.show_caret();
                Ok(())
            });
        }
        window.focus(&self.focus_handle(cx), cx);
    }

    pub fn point_at_revised_part(&mut self, id: Id, is_over: bool, cx: &mut Context<Self>) {
        let pointed = &mut self.revised.pointed;
        if is_over {
            *pointed = Some(id);
        } else if *pointed == Some(id) {
            *pointed = None;
        }
        cx.notify();
    }

    fn is_highlighted(&self, part: &RevisedPart) -> bool {
        self.revised.pointed == Some(part.id)
            || part
                .place
                .covers(self.page.document(), self.page.selection())
    }

    pub(super) fn mark_revisions(&mut self, frame: &mut Frame, cx: &App) {
        if !self.worn::<Aids>(cx).shows_revisions {
            return;
        }
        let tint = Theme::of(cx).accent.opacity(TINT_OPACITY);
        let parts = self.revised.parts_of(&self.page);
        for part in parts.iter().filter(|part| self.is_highlighted(part)) {
            let Some((anchor, caret)) = part.place.range(self.page.document()) else {
                continue;
            };
            let lines = Selection { anchor, caret };
            let mut areas = self.page.layout().selection_rectangles(lines);
            if matches!(part.place, RevisedPlace::Blocks(_)) {
                areas = joined_lines(areas).into_iter().map(with_room).collect();
            }
            self.tint(frame, areas, tint);
        }
    }

    pub(super) fn revision_marks(
        &mut self,
        has_paste_bar: bool,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        if !self.worn::<Aids>(cx).shows_revisions {
            return Vec::new();
        }
        let parts = self.revised.parts_of(&self.page);
        let mut shown = Vec::new();
        let mut taken = Vec::new();
        for (index, part) in parts.iter().enumerate() {
            let Some(marked) = self.marked(part) else {
                continue;
            };
            if matches!(part.place, RevisedPlace::Text { .. }) {
                shown.extend(marked.lines.iter().map(|line| underline(*line, cx)));
            }
            let is_highlighted = self.is_highlighted(part);
            shown.extend(mark(index, part, &marked, is_highlighted, cx));
            taken.extend(marked.lines.first().map(|line| Bounds {
                origin: point(marked.left, line.top()),
                size: size(width_of(part), line.size.height),
            }));
        }
        if !has_paste_bar {
            shown.extend(self.add_button(&taken, cx));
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
        let beside = areas.first().map_or(0.0, |area| area.x);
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
        Some(Marked {
            lines,
            left: self.left_in_margin(beside, width_of(part)),
        })
    }

    fn left_in_margin(&self, beside: f32, width: Pixels) -> Pixels {
        let text_right = self.page.paper().map_or_else(
            || self.sight.column_width(),
            |paper| {
                let text_width = paper.width - paper.margin_left - paper.margin_right;
                paper.page_left_near(beside) + text_width
            },
        );
        let edge = self.in_window(Rectangle::new(text_right, 0.0, 0.0, 0.0));
        let edge = edge.left() - self.area().left() + px(FROM_TEXT);
        edge.min(self.furthest_left(width))
    }

    fn furthest_left(&self, width: Pixels) -> Pixels {
        let area = self.area();
        area.size.width - gpui::px(self.covered().right) - width - px(AROUND)
    }

    fn add_button(
        &mut self,
        taken: &[Bounds<Pixels>],
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.page.selection().is_empty() || self.drag.is_some() {
            return None;
        }
        let caret = self.shown_caret()?;
        let caret_left = caret.x;
        let area = self.area();
        let caret = self.in_window(caret) - area.origin;
        if caret.bottom() <= px(0.0) || caret.top() >= area.size.height {
            return None;
        }
        let top = caret.top() + (caret.size.height - px(ADD_SIZE)) / 2.0;
        let own = px(ADD_SIZE);
        let beside = taken
            .iter()
            .filter(|mark| mark.top() < top + own && top < mark.bottom())
            .map(|mark| mark.right() + px(AROUND))
            .reduce(Pixels::max);
        let left = beside.unwrap_or_else(|| self.left_in_margin(caret_left, own));
        let left = left.min(self.furthest_left(own));
        let theme = Theme::of(cx);
        let button = div()
            .id("create-revision")
            .debug_selector(|| "create-revision".into())
            .role(Role::Button)
            .aria_label("New revision")
            .absolute()
            .left(left)
            .top(top)
            .size(px(ADD_SIZE))
            .flex()
            .items_center()
            .justify_center()
            .occlude()
            .cursor_pointer()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.surface)
            .text_color(theme.text)
            .hover(|style| style.bg(theme.hover))
            .child("+")
            .tooltip(|window, cx| Tooltip::new("New revision").build(window, cx))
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
    is_highlighted: bool,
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
            let number = div().bg(theme.surface).text_size(small_font_size());
            number.child(count.to_string())
        }));
    let trunk = (bottom - top - row_height).max(px(0.0));
    let trunk = div()
        .ml(px(AROUND + (DOT - LINE) / 2.0))
        .w(px(LINE))
        .h(if trunk < px(SHORTEST_TRUNK) {
            px(0.0)
        } else {
            trunk
        })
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
        .rounded(theme.radius)
        .text_color(theme.text)
        .when(is_highlighted, |mark| mark.bg(theme.accent_soft))
        .on_hover(cx.listener(move |view, is_over: &bool, _, cx| {
            view.point_at_revised_part(wanted, *is_over, cx);
        }))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::Page;
    use gpui::{Point, TestAppContext, VisualTestContext};
    use odist_core::{Document, DocumentParts, Node, Position, Text};
    use odist_scene::Layer;
    use odist_text::Typesetter;

    #[test]
    fn the_lines_of_a_block_become_one_area_in_each_column() {
        let lines = vec![
            Rectangle::new(10.0, 0.0, 200.0, 20.0),
            Rectangle::new(10.0, 20.0, 90.0, 20.0),
            Rectangle::new(10.0, 48.0, 150.0, 20.0),
            Rectangle::new(300.0, 0.0, 80.0, 20.0),
            Rectangle::new(300.0, 900.0, 80.0, 20.0),
        ];
        let joined = [
            Rectangle::new(10.0, 0.0, 200.0, 68.0),
            Rectangle::new(300.0, 0.0, 80.0, 20.0),
            Rectangle::new(300.0, 900.0, 80.0, 20.0),
        ];
        assert_eq!(joined_lines(lines), joined);
    }

    #[gpui::test]
    fn a_part_is_tinted_at_the_caret_and_when_it_is_pointed_at(cx: &mut TestAppContext) {
        cx.update(crate::start::prepare).unwrap();
        cx.update(|cx| {
            cx.set_global(Aids {
                shows_revisions: true,
                ..Aids::default()
            });
        });
        let nodes = ["one two", "three"].map(|text| Node::paragraph(Text::plain(text)));
        let parts = DocumentParts::in_order(Id::generate(), nodes.into());
        let document = Document::from_parts(parts).unwrap();
        let first = document.block_at(0).unwrap().id;
        let last = document.block_at(1).unwrap().id;
        let mut page = Page::new(document, Typesetter::with_bundled_fonts());
        page.select(Selection {
            anchor: Position::new(first, 4),
            caret: Position::new(first, 7),
        });
        page.create_revision().unwrap();
        let area = size(px(1100.0), px(700.0));
        let window = cx.open_window(area, |window, cx| EditorView::new(page, window, cx));
        let view = window.root(cx).unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.run_until_parked();
        let mut tints =
            |change: &dyn Fn(&mut EditorView, &mut Window, &mut Context<EditorView>)| {
                cx.update(|window, cx| {
                    view.update(cx, |view, cx| {
                        change(view, window, cx);
                        let bounds = Bounds::new(Point::default(), area);
                        view.frame(bounds, window, cx)
                            .layer(Layer::Highlights)
                            .fills
                            .len()
                    })
                })
            };
        let caret_at = |node: Id, offset: u32| {
            move |view: &mut EditorView, window: &mut Window, cx: &mut Context<EditorView>| {
                view.with_page(window, cx, |page| {
                    page.select(Selection::at(Position::new(node, offset)));
                });
            }
        };
        let point = |is_over: bool| {
            move |view: &mut EditorView, _: &mut Window, cx: &mut Context<EditorView>| {
                let part = revised_parts(view.page().document()).remove(0).id;
                view.point_at_revised_part(part, is_over, cx);
            }
        };
        assert_eq!(tints(&caret_at(first, 5)), 1);
        assert_eq!(tints(&caret_at(first, 1)), 0);
        assert_eq!(tints(&caret_at(last, 2)), 0);
        assert_eq!(tints(&point(true)), 1);
        assert_eq!(tints(&point(false)), 0);
        tints(&point(true));
        assert_eq!(tints(&caret_at(last, 1)), 0);
    }
}
