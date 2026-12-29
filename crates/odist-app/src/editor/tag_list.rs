use super::aids::Aids;
use super::commands::{EditorCommand, Step};
use super::of_window::OfWindow;
use super::paste_bar::corner_beside;
use super::view::EditorView;
use crate::theme::{Theme, px, row_height, small_font_size};
use gpui::{
    AnyElement, App, Context, Focusable, Global, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Role, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder,
    size,
};
use odist_core::edit::complete_tag;
use odist_core::{Selection, TagCount, WrittenTag, tag_begun_before, tag_key};
use odist_layout::Movement;
use std::sync::Arc;

const MOST_OFFERED: usize = 8;
const WIDTH: f32 = 220.0;
const ROW: f32 = 26.0;
const EDGE: f32 = 4.0;

#[derive(Clone, Default, PartialEq)]
pub struct KnownTags(pub Arc<[TagCount]>);

impl Global for KnownTags {}

impl OfWindow for KnownTags {}

pub(super) struct OfferedTags {
    begun: WrittenTag,
    names: Vec<Arc<str>>,
    chosen: Option<usize>,
    revision: u64,
    selection: Selection,
}

fn names_for(begun: &str, known: &[TagCount]) -> Vec<Arc<str>> {
    let begun = tag_key(begun);
    let fits = |tag: &&TagCount| {
        let key = tag_key(&tag.name);
        key != begun && key.starts_with(&begun)
    };
    let mut fitting: Vec<&TagCount> = known.iter().filter(fits).collect();
    fitting.sort_by_key(|tag| std::cmp::Reverse(tag.count));
    let fitting = fitting.into_iter().take(MOST_OFFERED);
    fitting.map(|tag| Arc::clone(&tag.name)).collect()
}

impl EditorView {
    pub(super) fn offer_tags(&mut self, cx: &mut Context<Self>) {
        let offered = self.tags_to_offer(cx);
        if offered.is_some() || self.offered_tags.is_some() {
            self.offered_tags = offered;
            cx.notify();
        }
    }

    fn tags_to_offer(&self, cx: &App) -> Option<OfferedTags> {
        let selection = self.page.selection();
        let is_typing = self.worn::<Aids>(cx).offers_tags
            && self.input_mode().takes_text()
            && selection.is_empty()
            && self.page.composed_text().is_none();
        if !is_typing {
            return None;
        }
        let text = self.page.document().node(selection.caret.node)?.text()?;
        let begun = tag_begun_before(text, selection.caret.offset)?;
        let names = names_for(&begun.name, &self.worn::<KnownTags>(cx).0);
        (!names.is_empty()).then(|| OfferedTags {
            begun,
            names,
            chosen: None,
            revision: self.page.revision(),
            selection,
        })
    }

    pub(super) fn close_offered_tags(&mut self, cx: &mut Context<Self>) -> bool {
        self.withdraw_outdated_tags();
        let was_open = self.offered_tags.take().is_some();
        if was_open {
            cx.notify();
        }
        was_open
    }

    pub(super) fn has_offered_tags(&self) -> bool {
        self.offered_tags.as_ref().is_some_and(|offered| {
            offered.revision == self.page.revision() && offered.selection == self.page.selection()
        })
    }

    fn withdraw_outdated_tags(&mut self) {
        if !self.has_offered_tags() {
            self.offered_tags = None;
        }
    }

    pub(super) fn run_in_offered_tags(
        &mut self,
        command: EditorCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.withdraw_outdated_tags();
        let Some(offered) = &mut self.offered_tags else {
            return false;
        };
        let last = offered.names.len() - 1;
        let chosen = offered.chosen;
        match command {
            EditorCommand::Move(Step::Layout(Movement::Down)) => {
                let next = chosen.map_or(0, |chosen| chosen + 1);
                offered.chosen = Some(if next > last { 0 } else { next });
                cx.notify();
                true
            }
            EditorCommand::Move(Step::Layout(Movement::Up)) => {
                let before = chosen.and_then(|chosen| chosen.checked_sub(1));
                offered.chosen = Some(before.unwrap_or(last));
                cx.notify();
                true
            }
            EditorCommand::BreakParagraph if chosen.is_some() => self.take_tag(None, window, cx),
            EditorCommand::TakeTag => self.take_tag(None, window, cx),
            _ => false,
        }
    }

    pub(super) fn take_tag(
        &mut self,
        index: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.withdraw_outdated_tags();
        let Some(offered) = self.offered_tags.take() else {
            return false;
        };
        let index = index.or(offered.chosen).unwrap_or(0);
        if let Some(name) = offered.names.get(index) {
            self.change(window, cx, |page| {
                let from = offered.begun.from;
                let edit = complete_tag(page.document(), page.selection(), from, name);
                page.commit(edit)
            });
        }
        cx.notify();
        true
    }

    pub(super) fn tag_list(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        self.withdraw_outdated_tags();
        if !self.focus_handle(cx).is_focused(window) {
            self.offered_tags = None;
        }
        self.offered_tags.as_ref()?;
        let caret = self.shown_caret()?;
        let caret = self.in_window(caret);
        let (area, covered) = (self.area(), self.covered());
        let offered = self.offered_tags.as_ref()?;
        let height = row_height(ROW) * offered.names.len() as f32 + 2.0 * (EDGE + 1.0);
        let own = size(px(WIDTH), px(height));
        let corner = corner_beside(caret, own, area, covered, false)?;
        let theme = Theme::of(cx);
        let mut rows = Vec::new();
        for (index, name) in offered.names.iter().enumerate() {
            let label = format!("#{name}");
            let is_chosen = offered.chosen == Some(index);
            let row = div()
                .id(("offered-tag", index))
                .debug_selector(move || format!("offered-tag-{}", index + 1))
                .role(Role::ListBoxOption)
                .aria_label(label.clone())
                .aria_selected(is_chosen)
                .h(px(row_height(ROW)))
                .px(px(8.0))
                .flex()
                .items_center()
                .rounded(theme.radius)
                .map(|row| match is_chosen {
                    true => row.bg(theme.accent_soft),
                    false => row.hover(|style| style.bg(theme.hover)),
                })
                .child(div().min_w_0().truncate().child(label))
                .on_click(cx.listener(move |view, _, window, cx| {
                    view.take_tag(Some(index), window, cx);
                }));
            rows.push(row);
        }
        let list = div()
            .id("offered-tags")
            .debug_selector(|| "offered-tags".into())
            .role(Role::ListBox)
            .aria_label("Tags")
            .absolute()
            .left(corner.x)
            .top(corner.y)
            .w(px(WIDTH))
            .p(px(EDGE))
            .occlude()
            .cursor_default()
            .rounded(theme.radius)
            .bg(theme.popup)
            .text_color(theme.text)
            .text_size(small_font_size())
            .border_1()
            .border_color(theme.border)
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .children(rows);
        Some(list.into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tags_used_most_are_offered_first() {
        let known = [("Plan", 1), ("plot", 3), ("Place", 2), ("war", 9)];
        let known = known.map(|(name, count)| TagCount {
            name: name.into(),
            count,
        });
        let offered = |begun| {
            let names = names_for(begun, &known);
            names.iter().map(ToString::to_string).collect::<Vec<_>>()
        };
        assert_eq!(offered("Pl"), ["plot", "Place", "Plan"]);
        assert_eq!(offered("plot"), [""; 0]);
        assert_eq!(offered("")[0], "war");
    }
}
