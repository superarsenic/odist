use super::aids::Aids;
use super::comments::{Wanted, Writer, Written};
use super::page::now;
use super::view::EditorView;
use crate::theme::{Theme, small_font_size};
use crate::theme::{on_screen, px, space};
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Context, FontWeight, Hsla, InteractiveElement,
    IntoElement, KeyBinding, ParentElement, Pixels, Role, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, actions, canvas, div, point,
    prelude::FluentBuilder, rgb, size, transparent_black,
};
use gpui_component::Sizable;
use gpui_component::input::Textarea;
use odist_core::edit::{Comment, Remark};
use odist_core::{Id, Selection};
use odist_scene::{Frame, Rectangle};

actions!(comment, [LeaveComment]);

const CONTEXT: &str = "OdistComment";
const WIDTH: f32 = 264.0;
const FROM_PAGE: f32 = 12.0;
const FROM_EDGE: f32 = 12.0;
const ROOM_FOR_MARKS: f32 = 90.0;
const BETWEEN: f32 = 8.0;
const BELOW_WORDS: f32 = 6.0;
const NARROWEST_TEXT: f32 = 420.0;
const ROUNDING: f32 = 1.0;
const MARK_COLOR: u32 = 0x00f5_b301;
const QUIET_MARK: f32 = 0.22;
const ACTIVE_MARK: f32 = 0.42;
const LINES_AT_REST: usize = 4;
const QUIET_PADDING: f32 = 4.0;
const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
const DAYS_COUNTED: i64 = 30;
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", LeaveComment, Some(CONTEXT))]);
}

struct Card {
    thread: Option<Id>,
    selection: Selection,
    is_active: bool,
    element: AnyElement,
}

fn placed(wanted: &[f32], heights: &[f32], fixed: usize) -> Vec<f32> {
    let mut tops = wanted.to_vec();
    for index in fixed + 1..tops.len() {
        let lowest = tops[index - 1] + heights[index - 1] + on_screen(BETWEEN);
        tops[index] = tops[index].max(lowest);
    }
    for index in (0..fixed.min(tops.len())).rev() {
        let highest = tops[index + 1] - on_screen(BETWEEN) - heights[index];
        tops[index] = tops[index].min(highest);
    }
    tops
}

fn quiet(button: Stateful<gpui::Div>) -> Stateful<gpui::Div> {
    button
        .border_color(transparent_black())
        .px(px(QUIET_PADDING))
        .py(px(0.0))
}

pub fn time_of(created_ms: i64) -> String {
    when(created_ms, now())
}

fn when(created_ms: i64, now_ms: i64) -> String {
    let passed = (now_ms - created_ms).max(0);
    match passed {
        _ if passed < MINUTE => "just now".into(),
        _ if passed < HOUR => format!("{} min ago", passed / MINUTE),
        _ if passed < DAY => format!("{} h ago", passed / HOUR),
        _ if passed < 2 * DAY => "1 day ago".into(),
        _ if passed < DAYS_COUNTED * DAY => format!("{} days ago", passed / DAY),
        _ => date(created_ms.div_euclid(DAY)),
    }
}

fn date(days_since_1970: i64) -> String {
    let days = days_since_1970 + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = (shifted_month + 2) % 12;
    let year = year_of_era + era * 400 + i64::from(month < 2);
    let month = MONTHS[usize::try_from(month).unwrap_or(0)];
    format!("{day} {month} {year}")
}

impl EditorView {
    pub(super) fn shown_comments(&self, cx: &App) -> Vec<Comment> {
        let aids = self.worn::<Aids>(cx);
        let written = self.remarks.written.as_ref();
        let written = written.and_then(|written| written.wanted.thread());
        let comments = self.page.comments();
        let is_shown = |comment: &&Comment| {
            let is_open = !comment.is_resolved || aids.shows_resolved_comments;
            (aids.shows_comments && is_open) || Some(comment.remark.id) == written
        };
        comments.iter().filter(is_shown).cloned().collect()
    }

    fn has_cards(&self, cx: &App) -> bool {
        let has_some = self.remarks.written.is_some() || !self.shown_comments(cx).is_empty();
        has_some && !self.remarks.are_in_panel
    }

    fn room_for_cards(&self, cx: &App) -> f32 {
        let marks = self.page.paper().is_none() && self.worn::<Aids>(cx).shows_revisions;
        let marks = if marks { ROOM_FOR_MARKS } else { 0.0 };
        on_screen(marks + FROM_PAGE + WIDTH + FROM_EDGE)
    }

    pub(super) fn room_beside_for_comments(&self, left: f32, cx: &App) -> Option<f32> {
        if !self.has_cards(cx) {
            return None;
        }
        let covered = self.covered();
        let free = self.sight.width() - covered.left - covered.right;
        let wanted = self.room_for_cards(cx);
        let sheet = self.page.paper().map_or(NARROWEST_TEXT, |paper| {
            paper.row_width() * self.sight.zoom().scale()
        });
        (sheet + left + wanted <= free + ROUNDING).then_some(wanted)
    }

    pub(super) fn comment_cards(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.remarks.are_in_panel {
            return None;
        }
        let shown = self.shown_comments(cx);
        let active = self.active_comment(&shown);
        if self.remarks.closed.is_some() && self.remarks.closed != active {
            self.remarks.closed = None;
        }
        let mut cards: Vec<Card> = Vec::new();
        for (index, comment) in shown.iter().enumerate() {
            let is_active = active == Some(comment.remark.id);
            let element = self.card(index, comment, is_active, window, cx);
            cards.push(Card {
                thread: Some(comment.remark.id),
                selection: Selection {
                    anchor: comment.start,
                    caret: comment.end,
                },
                is_active,
                element,
            });
        }
        if let Some(element) = self.new_card(window, cx) {
            let selection = self.pinned_selection().unwrap_or(self.page.selection());
            let document = self.page.document();
            let (start, _) = document.ordered(selection);
            let place = shown.iter().position(|comment| {
                let order = document.compare_positions(comment.start, start);
                order.is_some_and(std::cmp::Ordering::is_gt)
            });
            let card = Card {
                thread: None,
                selection,
                is_active: true,
                element,
            };
            cards.insert(place.unwrap_or(cards.len()), card);
        }
        if cards.is_empty() {
            return None;
        }
        let view = cx.entity();
        let painted = canvas(
            move |_, window, cx| view.update(cx, |view, cx| view.place_cards(cards, window, cx)),
            |_, cards: Vec<AnyElement>, window, cx| {
                for mut card in cards {
                    card.paint(window, cx);
                }
            },
        );
        Some(painted.absolute().inset_0().into_any_element())
    }

    pub(super) fn mark_comments(&mut self, frame: &mut Frame, cx: &App) {
        let shown = self.shown_comments(cx);
        let active = if self.remarks.are_in_panel {
            self.comment_in_use()
        } else {
            self.active_comment(&shown)
        };
        let is_strong = |id: Id| Some(id) == active || Some(id) == self.remarks.pointed;
        let is_shown = |id: Id| shown.iter().any(|comment| comment.remark.id == id);
        let mut marked: Vec<(Selection, bool)> = self
            .page
            .comments()
            .iter()
            .filter(|comment| is_shown(comment.remark.id) || is_strong(comment.remark.id))
            .map(|comment| {
                let selection = Selection {
                    anchor: comment.start,
                    caret: comment.end,
                };
                (selection, is_strong(comment.remark.id))
            })
            .collect();
        marked.extend(self.pinned_selection().map(|pinned| (pinned, true)));
        for (selection, is_active) in marked {
            let opacity = if is_active { ACTIVE_MARK } else { QUIET_MARK };
            self.mark(
                frame,
                selection,
                Hsla::from(rgb(MARK_COLOR)).opacity(opacity),
            );
        }
    }

    fn lines_of(&mut self, selection: Selection) -> Vec<Bounds<Pixels>> {
        let mut areas = self.page.layout().selection_rectangles(selection);
        if areas.is_empty() {
            areas.extend(self.page.layout_mut().caret_rectangle(selection.anchor));
        }
        areas.into_iter().map(|area| self.in_window(area)).collect()
    }

    fn place_cards(
        &mut self,
        cards: Vec<Card>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let area = self.area();
        let view_height = area.size.height;
        let is_beside = self.room_for_comments.is_some();
        let mut near = Vec::new();
        for mut card in cards {
            let lines = self.lines_of(card.selection);
            let Some(first) = lines.first().copied() else {
                continue;
            };
            let bottom = lines
                .iter()
                .map(Bounds::bottom)
                .fold(first.bottom(), Pixels::max);
            let is_near =
                bottom > area.top() - view_height && first.top() < area.bottom() + view_height;
            if !is_near {
                continue;
            }
            let is_closed = card.thread.is_some() && card.thread == self.remarks.closed;
            if !is_beside && (!card.is_active || is_closed) {
                continue;
            }
            let available = size(
                AvailableSpace::Definite(px(WIDTH)),
                AvailableSpace::MinContent,
            );
            let height = card.element.layout_as_root(available, window, cx).height;
            near.push((card, first, bottom, height));
        }
        let highest = area.top() + px(FROM_EDGE);
        let in_view = |top: Pixels, height: Pixels| {
            let lowest = area.bottom() - px(FROM_EDGE) - height;
            top.min(lowest).max(highest)
        };
        if !is_beside {
            let rightmost = area.right() - gpui::px(self.covered().right) - px(FROM_EDGE + WIDTH);
            let leftmost = area.left() + gpui::px(self.covered().left) + px(FROM_EDGE);
            let floating = near.into_iter().map(|(mut card, first, bottom, height)| {
                let below = bottom + px(BELOW_WORDS);
                let above = first.top() - px(BELOW_WORDS) - height;
                let fits_below = below + height <= area.bottom() - px(FROM_EDGE);
                let top = if fits_below || above < highest {
                    in_view(below, height)
                } else {
                    above
                };
                let left = first.left().min(rightmost).max(leftmost);
                card.element.prepaint_at(point(left, top), window, cx);
                card.element
            });
            return floating.collect();
        }
        let left = self.left_of_cards(cx);
        let fixed = near.iter().position(|(card, ..)| card.is_active);
        let wanted: Vec<f32> = near
            .iter()
            .map(|(card, first, bottom, height)| {
                let is_seen = *bottom > area.top() && first.top() < area.bottom();
                let top = if card.is_active && is_seen {
                    in_view(first.top(), *height)
                } else {
                    first.top()
                };
                top.into()
            })
            .collect();
        let heights: Vec<f32> = near.iter().map(|(.., height)| (*height).into()).collect();
        let tops = placed(&wanted, &heights, fixed.unwrap_or(0));
        let cards = near.into_iter().zip(tops).map(|((mut card, ..), top)| {
            card.element
                .prepaint_at(point(left, gpui::px(top)), window, cx);
            card.element
        });
        cards.collect()
    }

    fn left_of_cards(&self, cx: &App) -> Pixels {
        let sheet_right = self.page.paper().map_or_else(
            || self.sight.column_width(),
            |paper| paper.row_width() - paper.margin_left,
        );
        let edge = self.in_window(Rectangle::new(sheet_right, 0.0, 0.0, 0.0));
        edge.left() + gpui::px(self.room_for_cards(cx)) - px(WIDTH + FROM_EDGE)
    }

    pub(super) fn close_floating_comment(&mut self, cx: &mut Context<Self>) -> bool {
        if self.room_for_comments.is_some() || self.remarks.are_in_panel {
            return false;
        }
        let shown = self.shown_comments(cx);
        let active = self.active_comment(&shown);
        if active.is_none() || self.remarks.closed == active {
            return false;
        }
        self.remarks.closed = active;
        cx.notify();
        true
    }

    fn frame_of_card(
        id: impl Into<gpui::ElementId>,
        label: String,
        selector: String,
        is_active: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<gpui::Div> {
        let theme = Theme::of(cx);
        div()
            .id(id)
            .debug_selector(move || selector)
            .role(Role::Comment)
            .aria_label(label)
            .key_context(CONTEXT)
            .on_action(cx.listener(|view, _: &LeaveComment, window, cx| {
                view.leave_remark(window, cx);
            }))
            .on_scroll(cx.listener(Self::scroll))
            .occlude()
            .w(px(WIDTH))
            .p(space(10.0))
            .flex()
            .flex_col()
            .gap(space(8.0))
            .rounded(theme.radius)
            .border_1()
            .border_color(if is_active {
                theme.accent
            } else {
                theme.border
            })
            .bg(theme.popup)
            .text_size(small_font_size())
            .text_color(theme.text)
            .when(is_active, Styled::shadow_md)
    }

    fn card(
        &mut self,
        index: usize,
        comment: &Comment,
        is_active: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = comment.remark.id;
        let start = comment.start;
        let number = index + 1;
        let label = format!("Comment: {}", comment.remark.text);
        let mut card = Self::frame_of_card(
            ("comment", index),
            label,
            format!("comment-{number}"),
            is_active,
            cx,
        )
        .on_hover(cx.listener(move |view, is_over: &bool, _, cx| {
            view.point_at_comment(id, *is_over, cx);
        }))
        .children(self.thread(comment, is_active, window, cx));
        if !is_active {
            card = card
                .cursor_pointer()
                .on_click(cx.listener(move |view, _, window, cx| {
                    view.choose_comment(id, start, window, cx);
                }));
        }
        card.when(comment.is_resolved && !is_active, |card| card.opacity(0.6))
            .into_any_element()
    }

    pub fn thread_in_panel(
        &mut self,
        id: Id,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let comments = self.page.comments();
        let comment = comments.iter().find(|comment| comment.remark.id == id)?;
        let thread = self.thread(comment, true, window, cx);
        Some(Self::part_of_panel(cx).children(thread).into_any_element())
    }

    pub fn new_comment_in_panel(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.remark_being_written() != Some(Wanted::New) {
            return None;
        }
        let field = self.field_of_remark("Comment", window, cx);
        let part = Self::part_of_panel(cx)
            .id("new-comment")
            .debug_selector(|| "new-comment".into())
            .role(Role::Comment)
            .aria_label("New comment");
        Some(part.children(field).into_any_element())
    }

    fn part_of_panel(cx: &mut Context<Self>) -> gpui::Div {
        div()
            .key_context(CONTEXT)
            .on_action(cx.listener(|view, _: &LeaveComment, window, cx| {
                view.leave_remark(window, cx);
            }))
            .flex()
            .flex_col()
            .gap(space(8.0))
            .text_size(small_font_size())
    }

    fn thread(
        &mut self,
        comment: &Comment,
        is_active: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let id = comment.remark.id;
        let changed = match self.remarks.written.as_ref().map(|written| written.wanted) {
            Some(Wanted::Change { remark, .. }) => Some(remark),
            _ => None,
        };
        let is_answered = matches!(
            self.remarks.written.as_ref().map(|written| written.wanted),
            Some(Wanted::Answer(thread)) if thread == id
        );
        let mut parts = Vec::new();
        for remark in std::iter::once(&comment.remark).chain(&comment.replies) {
            parts.push(self.remark(remark, is_active, changed == Some(remark.id), window, cx));
        }
        if is_answered {
            parts.extend(self.field_of_remark("Answer", window, cx));
        } else if is_active {
            let resolve = if comment.is_resolved {
                "Open again"
            } else {
                "Resolve"
            };
            let is_resolved = !comment.is_resolved;
            let answer = self.small_button(id, "Answer", cx);
            let answer = answer.on_click(cx.listener(move |view, _, window, cx| {
                view.write_remark(Wanted::Answer(id), window, cx);
            }));
            let resolve = self.small_button(id, resolve, cx);
            let resolve = resolve.on_click(cx.listener(move |view, _, window, cx| {
                view.resolve_comment(id, is_resolved, window, cx);
            }));
            let revise = self.worn::<Aids>(cx).shows_revisions.then(|| {
                let revise = self.small_button(id, "New revision", cx);
                revise.on_click(cx.listener(move |view, _, window, cx| {
                    view.revise_comment(id, window, cx);
                }))
            });
            let buttons = div().flex().flex_wrap().gap(space(6.0));
            let buttons = buttons.child(answer).child(resolve).children(revise);
            parts.push(buttons.into_any_element());
        }
        parts
    }

    fn new_card(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let written = self.remarks.written.as_ref()?;
        if written.wanted != Wanted::New {
            return None;
        }
        let field = self.field_of_remark("Comment", window, cx);
        let label = "New comment".to_owned();
        let card = Self::frame_of_card("new-comment", label, "new-comment".into(), true, cx);
        Some(card.children(field).into_any_element())
    }

    fn field_of_remark(
        &mut self,
        verb: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let Written { wanted, text, .. } = self.remarks.written.as_ref()?;
        let owner = wanted.thread().unwrap_or(Id::NIL);
        let text = text.clone();
        let theme = Theme::of(cx);
        let is_focused = gpui::Focusable::focus_handle(&text, cx).is_focused(window);
        let edge = if is_focused {
            theme.accent
        } else {
            theme.border
        };
        let input = Textarea::new(&text).aria_label("Text of the comment");
        let input = div()
            .debug_selector(|| "comment-field".into())
            .rounded(theme.radius)
            .border_1()
            .border_color(edge)
            .bg(theme.control)
            .child(input.appearance(false).small().text_size(small_font_size()));
        let keep = self.small_button(owner, verb, cx);
        let keep = keep.on_click(cx.listener(|view, _, window, cx| view.keep_remark(window, cx)));
        let cancel = self.small_button(owner, "Cancel", cx);
        let cancel =
            cancel.on_click(cx.listener(|view, _, window, cx| view.leave_remark(window, cx)));
        let field = div()
            .flex()
            .flex_col()
            .gap(space(6.0))
            .child(input)
            .child(div().flex().gap(space(6.0)).child(keep).child(cancel));
        Some(field.into_any_element())
    }

    fn remark(
        &mut self,
        remark: &Remark,
        is_active: bool,
        is_changed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = Theme::of(cx);
        let writer = Writer::of(cx);
        let is_own = remark.author == writer.id;
        let name = writer.name_on(remark);
        let head = div()
            .flex()
            .justify_between()
            .gap(space(8.0))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(SharedString::from(name)),
            )
            .child(
                div()
                    .flex_none()
                    .text_color(theme.muted)
                    .child(time_of(remark.created_ms)),
            );
        let body = if is_changed {
            self.field_of_remark("Save", window, cx)
        } else {
            let lines = remark.text.lines();
            let lines = lines.map(|line| div().min_h(px(16.0)).child(line.to_owned()));
            let text = div().children(lines);
            let text = if is_active {
                text
            } else {
                text.max_h(px(LINES_AT_REST as f32 * 18.0))
                    .overflow_hidden()
            };
            Some(text.into_any_element())
        };
        let id = remark.id;
        let thread = self.thread_of(id);
        let buttons = (is_active && !is_changed).then(|| {
            let change = is_own.then(|| {
                let change = quiet(self.small_button(id, "Change", cx));
                change.on_click(cx.listener(move |view, _, window, cx| {
                    view.write_remark(Wanted::Change { thread, remark: id }, window, cx);
                }))
            });
            let delete = quiet(self.small_button(id, "Delete", cx));
            let delete = delete.on_click(cx.listener(move |view, _, window, cx| {
                view.delete_remark(id, window, cx);
            }));
            div()
                .flex()
                .gap(px(4.0))
                .ml(px(-QUIET_PADDING - 1.0))
                .text_color(theme.muted)
                .children(change)
                .child(delete)
        });
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(head)
            .children(body)
            .children(buttons)
            .into_any_element()
    }

    fn thread_of(&self, remark: Id) -> Id {
        let comments = self.page.comments();
        let thread = comments
            .iter()
            .find(|comment| comment.replies.iter().any(|reply| reply.id == remark));
        thread.map_or(remark, |comment| comment.remark.id)
    }

    fn small_button(
        &mut self,
        owner: Id,
        label: &'static str,
        cx: &mut Context<Self>,
    ) -> Stateful<gpui::Div> {
        let theme = Theme::of(cx);
        let focus = self.remarks.buttons.entry((owner, label));
        let focus = focus.or_insert_with(|| cx.focus_handle().tab_stop(true));
        div()
            .id(SharedString::from(format!("{label}-{owner}")))
            .debug_selector(move || format!("comment-{label}"))
            .role(Role::Button)
            .aria_label(label)
            .track_focus(focus)
            .px(px(8.0))
            .py(px(2.0))
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .cursor_pointer()
            .hover(|style| style.bg(theme.hover))
            .active(|style| style.bg(theme.pressed))
            .focus(|style| style.border_color(theme.accent))
            .child(label)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::Page;
    use gpui::{Point, TestAppContext, VisualTestContext};
    use odist_core::edit::{Author, add_comment, resolve_comment};
    use odist_core::{Document, DocumentParts, Node, Position, Text};
    use odist_scene::Layer;
    use odist_text::Typesetter;

    #[gpui::test]
    fn commented_words_are_marked_below_the_letters_and_the_active_ones_more(
        cx: &mut TestAppContext,
    ) {
        cx.update(crate::start::prepare).unwrap();
        cx.update(|cx| {
            cx.set_global(Aids {
                shows_comments: true,
                ..Aids::default()
            });
        });
        let nodes = vec![Node::paragraph(Text::plain("one two three"))];
        let parts = DocumentParts::in_order(Id::generate(), nodes);
        let document = Document::from_parts(parts).unwrap();
        let node = document.first_block().unwrap().id;
        let at = |offset| Position::new(node, offset);
        let mut page = Page::new(document, Typesetter::with_bundled_fonts());
        let author = Author {
            id: Id::NIL,
            name: "",
        };
        for (from, to) in [(0, 3), (8, 13)] {
            let words = Selection {
                anchor: at(from),
                caret: at(to),
            };
            let edit = add_comment(page.document(), words, author, "Why?", 0).unwrap();
            page.commit(edit).unwrap();
        }
        page.select(Selection::at(at(10)));
        let area = size(px(1300.0), px(700.0));
        let window = cx.open_window(area, |window, cx| EditorView::new(page, window, cx));
        let view = window.root(cx).unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.run_until_parked();
        let mut frame_after = |change: &dyn Fn(&mut EditorView, &mut Context<EditorView>)| {
            cx.update(|window, cx| {
                let bounds = Bounds::new(Point::default(), area);
                view.update(cx, |view, cx| {
                    change(view, cx);
                    view.frame(bounds, window, cx)
                })
            })
        };
        let frame = frame_after(&|_, _| ());
        let marks = &frame.layer(Layer::Highlights).fills;
        assert_eq!(marks.len(), 2);
        assert!(marks[0].area.right() < marks[1].area.x);
        assert!(marks[0].color.alpha < marks[1].color.alpha);
        let letters = &frame.layer(Layer::Text).glyphs[0];
        assert!((letters.origin.x - marks[0].area.x).abs() < 1.0);

        let strong = marks[1].color.alpha;
        let first = |view: &EditorView| view.page().comments()[0].remark.id;
        let pointed = frame_after(&|view, cx| view.point_at_comment(first(view), true, cx));
        let marks = &pointed.layer(Layer::Highlights).fills;
        assert!((marks[0].color.alpha - strong).abs() < f32::EPSILON);
        let resolved = frame_after(&|view, cx| {
            let id = first(view);
            view.point_at_comment(id, false, cx);
            let page = view.page();
            let edit = resolve_comment(page.document(), page.selection(), id, true).unwrap();
            view.page.commit(edit).unwrap();
        });
        assert_eq!(resolved.layer(Layer::Highlights).fills.len(), 1);
        let pointed = frame_after(&|view, cx| view.point_at_comment(first(view), true, cx));
        assert_eq!(pointed.layer(Layer::Highlights).fills.len(), 2);
        let in_the_tab = frame_after(&|view, cx| {
            view.point_at_comment(first(view), false, cx);
            view.show_comments_in_panel(true, cx);
            view.page.select(Selection::at(at(1)));
        });
        assert_eq!(in_the_tab.layer(Layer::Highlights).fills.len(), 2);
    }

    #[test]
    fn cards_keep_their_height_beside_the_words_unless_they_would_overlap() {
        let heights = [50.0, 50.0, 50.0];
        assert_eq!(
            placed(&[0.0, 100.0, 300.0], &heights, 0),
            [0.0, 100.0, 300.0]
        );
        assert_eq!(placed(&[0.0, 10.0, 20.0], &heights, 0), [0.0, 58.0, 116.0]);
        assert_eq!(
            placed(&[0.0, 10.0, 20.0], &heights, 2),
            [-96.0, -38.0, 20.0]
        );
        assert_eq!(placed(&[0.0, 10.0, 20.0], &heights, 1), [-48.0, 10.0, 68.0]);
        assert!(placed(&[], &[], 0).is_empty());
    }

    #[test]
    fn the_time_of_a_comment_is_told_in_words_and_later_as_a_date() {
        let now = 1_798_329_600_000;
        assert_eq!(when(now + HOUR, now), "just now");
        assert_eq!(when(now - 5 * MINUTE, now), "5 min ago");
        assert_eq!(when(now - 3 * HOUR, now), "3 h ago");
        assert_eq!(when(now - DAY, now), "1 day ago");
        assert_eq!(when(now - 29 * DAY, now), "29 days ago");
        assert_eq!(when(0, now), "1 Jan 1970");
        assert_eq!(date(11_016), "29 Feb 2000");
        assert_eq!(date(20_818), "31 Dec 2026");
    }
}
