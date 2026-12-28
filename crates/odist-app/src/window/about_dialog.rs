use super::button::button;
use super::dialogs::{Dismiss, field, frame, heading};
use super::fields::section;
use super::main_window::NAME;
use crate::licences::{Licences, Part, licences};
use crate::platform::room_in;
use crate::theme::px;
use crate::theme::{Theme, small_font_size};
use crate::theme::{in_units, row_height, space};
use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, KeyBinding, ListAlignment, ListState, MouseButton, ParentElement, Render, Role,
    ScrollStrategy, SharedString, StatefulInteractiveElement, Styled, Subscription,
    UniformListScrollHandle, Window, actions, div, list, prelude::FluentBuilder, uniform_list,
};
use gpui_component::FocusTrapElement;
use gpui_component::input::{Input, InputEvent, InputState};
use std::ops::Range;
use std::sync::Arc;

actions!(about, [Next, Previous, PageDown, PageUp]);

const CONTEXT: &str = "OdistAbout";
const LICENCE: &str = "Free software under the GNU GPL, version 3 or later";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const WIDTH: f32 = 860.0;
const LIST_WIDTH: f32 = 270.0;
const HEIGHT: f32 = 420.0;
const ROOM_AROUND: f32 = 260.0;
const LEAST_HEIGHT: f32 = 120.0;
const ROW_HEIGHT: f32 = 42.0;
const LINE_HEIGHT: f32 = 18.0;
const DRAWN_AHEAD: f32 = 200.0;

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("down", Next, Some(CONTEXT)),
        KeyBinding::new("up", Previous, Some(CONTEXT)),
        KeyBinding::new("pagedown", PageDown, Some(CONTEXT)),
        KeyBinding::new("pageup", PageUp, Some(CONTEXT)),
    ]);
}

pub struct Closed;

pub struct AboutDialog {
    licences: Arc<Licences>,
    query: Entity<InputState>,
    found: Vec<Part>,
    selected: usize,
    rows: UniformListScrollHandle,
    text: SharedString,
    lines: Vec<SharedString>,
    text_scroll: ListState,
    container: FocusHandle,
    close: FocusHandle,
    _typing: Subscription,
}

impl EventEmitter<Closed> for AboutDialog {}

impl AboutDialog {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let query = cx.new(|cx| InputState::new(window, cx).placeholder("Search"));
        let typing = cx.subscribe(&query, |dialog, query, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let wanted = query.read(cx).value();
                dialog.find(&wanted);
                cx.notify();
            }
        });
        let mut dialog = Self {
            licences: licences(cx),
            query,
            found: Vec::new(),
            selected: 0,
            rows: UniformListScrollHandle::new(),
            text: SharedString::default(),
            lines: Vec::new(),
            text_scroll: ListState::new(0, ListAlignment::Top, px(DRAWN_AHEAD)),
            container: cx.focus_handle(),
            close: cx.focus_handle(),
            _typing: typing,
        };
        dialog.find("");
        dialog
    }

    fn find(&mut self, wanted: &str) {
        let parts = self.licences.parts().iter();
        self.found = parts.filter(|part| part.fits(wanted)).cloned().collect();
        self.select(0);
    }

    fn select(&mut self, index: usize) {
        self.selected = index.min(self.found.len().saturating_sub(1));
        self.rows
            .scroll_to_item(self.selected, ScrollStrategy::Nearest);
        let part = self.found.get(self.selected);
        self.text = part
            .map(|part| self.licences.text_of(part))
            .unwrap_or_default()
            .into();
        let lines = self.text.lines();
        self.lines = lines.map(|line| line.to_owned().into()).collect();
        self.text_scroll.reset(self.lines.len());
    }

    fn turn_page(&self, direction: f32, cx: &mut Context<Self>) {
        let page = self.text_scroll.viewport_bounds().size.height - px(LINE_HEIGHT);
        self.text_scroll.scroll_by(page * direction);
        cx.notify();
    }

    fn row(&self, index: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = Theme::of(cx);
        let part = &self.found[index];
        let is_selected = index == self.selected;
        div()
            .id(("part", index))
            .debug_selector(move || format!("part-{index}"))
            .role(Role::ListBoxOption)
            .aria_label(part.title.clone())
            .aria_description(part.licence.clone())
            .aria_selected(is_selected)
            .aria_position_in_set(index + 1)
            .aria_size_of_set(self.found.len())
            .when(
                is_selected,
                StatefulInteractiveElement::aria_active_descendant,
            )
            .h(px(row_height(ROW_HEIGHT)))
            .w_full()
            .px(px(8.0))
            .flex()
            .flex_col()
            .justify_center()
            .rounded(theme.radius)
            .map(|row| {
                if is_selected {
                    row.bg(theme.accent_soft)
                } else {
                    row.hover(|style| style.bg(theme.hover))
                }
            })
            .child(div().truncate().child(part.title.clone()))
            .child(
                div()
                    .truncate()
                    .text_size(small_font_size())
                    .text_color(theme.detail(is_selected))
                    .child(part.licence.clone()),
            )
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(move |dialog, _, _, cx| {
                dialog.select(index);
                cx.notify();
            }))
    }

    fn parts(&self, height: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let rows = cx.processor(|dialog: &mut Self, range: Range<usize>, _, cx| {
            let mut rows = Vec::new();
            for index in range {
                rows.push(dialog.row(index, cx));
            }
            rows
        });
        div()
            .id("about-parts")
            .role(Role::ListBox)
            .aria_label("Parts")
            .flex_none()
            .w(px(LIST_WIDTH))
            .h(px(height))
            .child(
                uniform_list("parts", self.found.len(), rows)
                    .track_scroll(&self.rows)
                    .size_full(),
            )
    }

    fn licence_text(&self, height: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = Theme::of(cx);
        let line = cx.processor(|dialog: &mut Self, index: usize, _, _| {
            div()
                .debug_selector(move || format!("licence-line-{index}"))
                .w_full()
                .min_h(px(LINE_HEIGHT))
                .line_height(px(LINE_HEIGHT))
                .child(dialog.lines.get(index).cloned().unwrap_or_default())
                .into_any_element()
        });
        div()
            .id("about-text")
            .debug_selector(|| "about-text".into())
            .role(Role::Document)
            .aria_label(self.text.clone())
            .flex_1()
            .min_w_0()
            .h(px(height))
            .p(space(10.0))
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .text_size(small_font_size())
            .child(list(self.text_scroll.clone(), line).size_full())
    }

    fn move_by(&mut self, step: isize, cx: &mut Context<Self>) {
        self.select(self.selected.saturating_add_signed(step));
        cx.notify();
    }
}

impl Focusable for AboutDialog {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        if self.licences.parts().is_empty() {
            self.close.clone()
        } else {
            self.query.focus_handle(cx)
        }
    }
}

impl Render for AboutDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = Theme::of(cx).muted;
        let has_parts = !self.licences.parts().is_empty();
        let room = in_units(room_in(window).height) - ROOM_AROUND;
        let height = room.clamp(LEAST_HEIGHT, HEIGHT);
        let shown = has_parts.then(|| {
            let input = Input::new(&self.query).aria_label("Search the parts");
            let search = div().flex().child(field(&self.query, input, window, cx));
            let both = div()
                .flex()
                .gap(space(12.0))
                .child(self.parts(height, cx))
                .child(self.licence_text(height, cx));
            div()
                .flex()
                .flex_col()
                .gap(space(8.0))
                .child(search)
                .child(both)
        });
        let nothing = (!has_parts).then(|| {
            div()
                .text_color(muted)
                .child("This build was made without the licence texts.")
        });
        let close = button("close", "Close", &self.close, cx)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(Closed)));
        let content = div()
            .key_context(CONTEXT)
            .on_action(cx.listener(|dialog, _: &Next, _, cx| dialog.move_by(1, cx)))
            .on_action(cx.listener(|dialog, _: &Previous, _, cx| dialog.move_by(-1, cx)))
            .on_action(cx.listener(|dialog, _: &PageDown, _, cx| dialog.turn_page(1.0, cx)))
            .on_action(cx.listener(|dialog, _: &PageUp, _, cx| dialog.turn_page(-1.0, cx)))
            .flex()
            .flex_col()
            .gap(space(8.0))
            .child(heading(NAME))
            .child(div().text_color(muted).child(format!("Version {VERSION}")))
            .child(div().text_color(muted).child(LICENCE))
            .child(section("LICENCES OF THE PARTS", cx))
            .children(shown)
            .children(nothing)
            .child(div().flex().justify_end().child(close));
        frame(WIDTH, cx)
            .role(Role::Dialog)
            .aria_label(format!("About {NAME}, version {VERSION}"))
            .debug_selector(|| "about-dialog".into())
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(Closed)))
            .child(content)
            .focus_trap("about", &self.container)
    }
}
