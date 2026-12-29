use super::dialogs::{error_text, field};
use super::palette_entries::{Choice, Entry, Offered};
use crate::theme::{Theme, font_size, small_font_size};
use crate::theme::{px, row_height, space};
use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    HighlightStyle, InteractiveElement, IntoElement, KeyBinding, ParentElement, Render, Role,
    ScrollStrategy, SharedString, StatefulInteractiveElement, Styled, StyledText, Subscription,
    UniformListScrollHandle, Window, actions, div, prelude::FluentBuilder, uniform_list,
};
use gpui_component::FocusTrapElement;
use gpui_component::input::{Input, InputEvent, InputState, Position};
use gpui_component::tooltip::Tooltip;

actions!(palette, [Next, Previous, Dismiss]);

const CONTEXT: &str = "OdistPalette";
const SEARCH: &str = "Search chapters, > commands, @ headings, : paragraph";
const WIDTH: f32 = 600.0;
const TOP: f32 = 56.0;
const ROW_HEIGHT: f32 = 34.0;
const MOST_ROWS: usize = 10;
const INDENT: f32 = 12.0;
const WIDEST_DETAIL: f32 = 220.0;
const WIDEST_PATH: f32 = 340.0;

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("escape", Dismiss, Some(CONTEXT)),
        KeyBinding::new("down", Next, Some(CONTEXT)),
        KeyBinding::new("up", Previous, Some(CONTEXT)),
    ]);
}

pub enum PaletteEvent {
    Chosen(Choice),
    Dismissed,
}

pub struct Palette {
    offered: Offered,
    query: Entity<InputState>,
    entries: Vec<Entry>,
    selected: usize,
    error: Option<SharedString>,
    scroll: UniformListScrollHandle,
    container: FocusHandle,
    _keys: Subscription,
}

impl EventEmitter<PaletteEvent> for Palette {}

impl Palette {
    pub fn new(offered: Offered, query: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let entries = offered.entries(query);
        let placeholder = offered.title().unwrap_or(SEARCH.into());
        let prefix = u32::try_from(query.chars().count()).unwrap_or_default();
        let query = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(placeholder)
                .default_value(query.to_owned())
        });
        query.update(cx, |query, cx| {
            query.set_cursor_position(Position::new(0, prefix), window, cx);
        });
        let keys = cx.subscribe(
            &query,
            |palette, query, event: &InputEvent, cx| match event {
                InputEvent::PressEnter { .. } => palette.choose(palette.selected, cx),
                InputEvent::Change => {
                    palette.error = None;
                    palette.entries = palette.offered.entries(&query.read(cx).value());
                    palette.select(0, cx);
                }
                _ => {}
            },
        );
        let selected = if query.read(cx).value().is_empty() {
            offered.first_selected()
        } else {
            0
        };
        let scroll = UniformListScrollHandle::new();
        scroll.scroll_to_item(selected, ScrollStrategy::Center);
        Self {
            offered,
            query,
            entries,
            selected,
            error: None,
            scroll,
            container: cx.focus_handle(),
            _keys: keys,
        }
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn refuse(&mut self, error: String, cx: &mut Context<Self>) {
        self.error = Some(error.into());
        cx.notify();
    }

    pub fn select_query(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.query
            .update(cx, |query, cx| query.select_all(window, cx));
    }

    pub fn offer(&mut self, offered: Offered, cx: &mut Context<Self>) {
        let entries = offered.entries(&self.query.read(cx).value());
        let earlier = std::mem::replace(&mut self.entries, entries);
        let chosen = earlier.get(self.selected).filter(|_| self.selected > 0);
        let mut entries = self.entries.iter();
        let place =
            chosen.and_then(|chosen| entries.position(|entry| entry.choice == chosen.choice));
        self.offered = offered;
        self.select(place.unwrap_or_default(), cx);
    }

    fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        self.selected = index.min(self.entries.len().saturating_sub(1));
        self.scroll
            .scroll_to_item(self.selected, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn choose(&self, index: usize, cx: &mut Context<Self>) {
        let choice = self
            .entries
            .get(index)
            .and_then(|entry| entry.choice.clone());
        if let Some(choice) = choice {
            cx.emit(PaletteEvent::Chosen(choice));
        }
    }

    fn row(&self, index: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = Theme::of(cx);
        let entry = &self.entries[index];
        let bold = HighlightStyle::from(FontWeight::BOLD);
        let marks = entry.matched.iter().map(|range| (range.clone(), bold));
        let title = StyledText::new(entry.title.clone()).with_highlights(marks.collect::<Vec<_>>());
        let is_selected = index == self.selected;
        let badge = (!entry.badge.is_empty()).then(|| {
            div()
                .flex_none()
                .px(px(6.0))
                .rounded(theme.small_radius)
                .border_1()
                .border_color(theme.border)
                .bg(theme.background)
                .text_size(small_font_size())
                .text_color(theme.detail(is_selected))
                .child(SharedString::from(entry.badge.clone()))
        });
        let is_path = matches!(entry.choice, Some(Choice::Project(_)));
        let detail = div()
            .flex_none()
            .max_w(px(if is_path { WIDEST_PATH } else { WIDEST_DETAIL }))
            .truncate()
            .when(is_path, Styled::text_ellipsis_middle)
            .text_size(small_font_size())
            .text_color(theme.detail(is_selected))
            .child(SharedString::from(entry.detail.clone()));
        div()
            .id(("entry", index))
            .debug_selector(move || format!("entry-{index}"))
            .role(Role::ListBoxOption)
            .aria_label(entry.title.clone())
            .aria_description(entry.described())
            .aria_selected(is_selected)
            .aria_position_in_set(index + 1)
            .aria_size_of_set(self.entries.len())
            .when(
                is_selected,
                StatefulInteractiveElement::aria_active_descendant,
            )
            .h(px(row_height(ROW_HEIGHT)))
            .w_full()
            .pl(px(10.0 + INDENT * f32::from(entry.indent)))
            .pr(px(10.0))
            .flex()
            .items_center()
            .gap(space(10.0))
            .rounded(theme.radius)
            .map(|row| {
                if is_selected {
                    row.bg(theme.accent_soft)
                } else {
                    row.hover(|style| style.bg(theme.hover))
                }
            })
            .child(div().flex_1().min_w_0().truncate().child(title))
            .children(entry.state.map(|is_on| {
                let state = if is_on { "On" } else { "Off" };
                div()
                    .debug_selector(move || format!("state-{state}"))
                    .flex_none()
                    .text_size(small_font_size())
                    .text_color(if is_on {
                        theme.accent
                    } else {
                        theme.detail(is_selected)
                    })
                    .child(state)
            }))
            .child(detail)
            .children(badge)
            .when_some(entry.explanation, |row, explanation| {
                row.tooltip(move |window, cx| Tooltip::new(explanation).build(window, cx))
            })
            .on_click(cx.listener(move |palette, _, _, cx| palette.choose(index, cx)))
    }

    fn list(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let count = self.entries.len();
        let rows = cx.processor(|palette: &mut Self, range: std::ops::Range<usize>, _, cx| {
            let mut rows = Vec::new();
            for index in range {
                rows.push(palette.row(index, cx));
            }
            rows
        });
        div()
            .id("palette-results")
            .role(Role::ListBox)
            .aria_label("Results")
            .h(px(row_height(ROW_HEIGHT) * shown_rows(count)))
            .child(
                uniform_list("palette-list", count, rows)
                    .track_scroll(&self.scroll)
                    .size_full(),
            )
    }
}

fn shown_rows(count: usize) -> f32 {
    u16::try_from(count.min(MOST_ROWS)).map_or(0.0, f32::from)
}

impl Focusable for Palette {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.query.focus_handle(cx)
    }
}

impl Render for Palette {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let input = Input::new(&self.query).aria_label("Search");
        let nothing = self.entries.is_empty().then(|| {
            div()
                .p(space(8.0))
                .text_color(theme.muted)
                .child(self.offered.nothing_found(&self.query.read(cx).value()))
        });
        let list = self.list(cx);
        let title = self.offered.title().unwrap_or("Command palette".into());
        let panel = div()
            .id("palette")
            .debug_selector(|| "palette".into())
            .role(Role::Dialog)
            .aria_label(title)
            .key_context(CONTEXT)
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(PaletteEvent::Dismissed)))
            .on_action(cx.listener(|palette, _: &Next, _, cx| {
                palette.select(palette.selected + 1, cx);
            }))
            .on_action(cx.listener(|palette, _: &Previous, _, cx| {
                palette.select(palette.selected.saturating_sub(1), cx);
            }))
            .on_mouse_down_out(cx.listener(|_, _, _, cx| cx.emit(PaletteEvent::Dismissed)))
            .occlude()
            .w(px(WIDTH))
            .max_w_full()
            .p(px(6.0))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .rounded(theme.popup_radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popup)
            .shadow_lg()
            .text_size(font_size())
            .text_color(theme.text)
            .child(div().flex().child(field(&self.query, input, window, cx)))
            .children(self.error.clone().map(error_text))
            .child(list)
            .children(nothing)
            .focus_trap("palette-focus", &self.container);
        div()
            .absolute()
            .top(px(TOP))
            .left_0()
            .right_0()
            .px(px(24.0))
            .flex()
            .justify_center()
            .child(panel)
    }
}
