use super::dialogs::field;
use super::fields::DISABLED_OPACITY;
use super::toolbar::{described, icon};
use crate::editor::Page;
use crate::files::Project;
use crate::platform::room_in;
use crate::theme::SYSTEM_FONT;
use crate::theme::px;
use crate::theme::{Theme, font_size, small_font_size};
use crate::theme::{in_units, row_height, space};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, EntityInputHandler, EventEmitter, FocusHandle,
    Focusable, FontWeight, InteractiveElement, IntoElement, KeyBinding, ParentElement, Render,
    Role, ScrollStrategy, SharedString, StatefulInteractiveElement, Styled, Subscription,
    UniformListScrollHandle, Window, actions, div, prelude::FluentBuilder, uniform_list,
};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::tooltip::Tooltip;
use odist_core::StyleRef;
use odist_core::style::{ParagraphLook, within_text_sizes};
use std::collections::HashSet;
use std::ops::Range;
use std::sync::Arc;

actions!(
    chooser,
    [
        Next, Previous, PageDown, PageUp, Accept, Update, Leave, Dismiss
    ]
);

const CONTEXT: &str = "OdistChooser";
const COMMON_SIZES: [f64; 16] = [
    8.0, 9.0, 10.0, 11.0, 12.0, 14.0, 16.0, 18.0, 20.0, 24.0, 28.0, 32.0, 36.0, 48.0, 60.0, 72.0,
];
const TENTHS: f64 = 10.0;
const ROW_HEIGHT: f32 = 34.0;
const SIZE_ROW_HEIGHT: f32 = 26.0;
const TALLEST_LIST: f32 = 420.0;
const ROOM_ABOVE_AND_BELOW: f32 = 140.0;
const FOOTER_ICON: f32 = 16.0;
const PADDING: f32 = 4.0;
const PAGE: usize = 7;
const PLAIN_PREVIEW: f64 = 13.0;
const PREVIEW_GROWTH: f64 = 6.0;
const PREVIEW_SIZES: [f64; 2] = [12.0, 22.0];
const FONT_PREVIEW: f32 = 18.0;
const UPDATE_BUTTON: f32 = 26.0;
const UPDATE_ICON: f32 = 14.0;

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("escape", Dismiss, Some(CONTEXT)),
        KeyBinding::new("down", Next, Some(CONTEXT)),
        KeyBinding::new("up", Previous, Some(CONTEXT)),
        KeyBinding::new("pagedown", PageDown, Some(CONTEXT)),
        KeyBinding::new("pageup", PageUp, Some(CONTEXT)),
        KeyBinding::new("enter", Accept, Some(CONTEXT)),
        KeyBinding::new("alt-enter", Update, Some(CONTEXT)),
        KeyBinding::new("tab", Leave, Some(CONTEXT)),
    ]);
}

#[derive(Clone, Debug, PartialEq)]
pub enum Picked {
    Style(StyleRef),
    Font(Arc<str>),
    Size(f64),
}

pub enum ChooserEvent {
    Picked(Picked),
    StyleUpdated(StyleRef),
    StylesWanted,
    Dismissed,
}

#[derive(Clone, Debug)]
pub struct StyleOffer {
    pub style: StyleRef,
    pub name: String,
    pub keys: String,
    pub look: ParagraphLook,
    pub can_match_text: bool,
}

#[derive(Clone, Debug, Default)]
pub struct FontOffer {
    pub current: Option<Arc<str>>,
    pub title: &'static str,
    pub of_style: Arc<str>,
    pub in_project: Vec<Arc<str>>,
    pub all: Vec<Arc<str>>,
}

enum Offered {
    Styles(Vec<StyleOffer>, StyleRef),
    Fonts(FontOffer),
    Sizes(Option<f64>),
}

enum Line {
    Header(&'static str),
    Style(usize),
    Font(Arc<str>),
    Size(f64),
    EditStyles,
}

pub struct Chooser {
    offered: Offered,
    typed: Option<Entity<InputState>>,
    lines: Vec<Line>,
    selected: Option<usize>,
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
    _typing: Option<Subscription>,
}

impl EventEmitter<ChooserEvent> for Chooser {}

pub fn written_size(points: f64) -> String {
    let tenths = (points * TENTHS).round() / TENTHS;
    format!("{tenths}")
}

fn read_size(text: &str) -> Option<f64> {
    let number = text.trim().trim_end_matches(['p', 't']).trim_end();
    let points: f64 = number.replace(',', ".").parse().ok()?;
    (points.is_finite() && points > 0.0)
        .then(|| (within_text_sizes(points) * TENTHS).round() / TENTHS)
}

fn is_part_of_size(text: &str) -> bool {
    text.chars()
        .all(|letter| letter.is_ascii_digit() || matches!(letter, '.' | ',' | ' ' | 'p' | 't'))
}

pub fn shown_name(family: &str) -> &str {
    if family == SYSTEM_FONT {
        "System font"
    } else {
        family
    }
}

impl FontOffer {
    pub fn for_interface(project: &Project, current: &str) -> Self {
        Self {
            current: Some(current.into()),
            title: "USUAL FONT",
            of_style: SYSTEM_FONT.into(),
            in_project: Vec::new(),
            all: project.font_families().into_iter().map(Arc::from).collect(),
        }
    }

    pub fn of(
        project: &Project,
        page: Option<&Page>,
        (current, of_style): (Option<Arc<str>>, Arc<str>),
    ) -> Self {
        let styles = project.styles().paragraphs.keys();
        let of_styles = styles.map(|style| {
            let look = project.resolved_styles().paragraph(style);
            Arc::clone(&look.font_family)
        });
        let in_chapter = page.map(Page::fonts_in_chapter).unwrap_or_default();
        Self {
            current,
            title: "FONT OF THE STYLE",
            of_style,
            in_project: of_styles.chain(in_chapter).collect(),
            all: project.font_families().into_iter().map(Arc::from).collect(),
        }
    }

    fn lines(&self, query: &str) -> Vec<Line> {
        let query = query.to_lowercase();
        let fits = |name: &str| {
            let name = shown_name(name).to_lowercase();
            query.split_whitespace().all(|word| name.contains(word))
        };
        let groups = [
            (self.title, std::slice::from_ref(&self.of_style)),
            ("IN THIS PROJECT", &self.in_project),
            ("ALL FONTS", &self.all),
        ];
        let mut listed = HashSet::new();
        let mut lines = Vec::new();
        for (title, names) in groups {
            let new = names
                .iter()
                .filter(|name| !name.is_empty() && fits(name) && listed.insert(Arc::clone(name)));
            let mut new = new.map(|name| Line::Font(Arc::clone(name))).peekable();
            if new.peek().is_some() {
                lines.push(Line::Header(title));
            }
            lines.extend(new);
        }
        lines
    }
}

impl Offered {
    fn lines(&self, query: &str) -> Vec<Line> {
        match self {
            Self::Styles(styles, _) => {
                let styles = (0..styles.len()).map(Line::Style);
                styles.chain([Line::EditStyles]).collect()
            }
            Self::Fonts(fonts) => fonts.lines(query),
            Self::Sizes(_) => COMMON_SIZES.map(Line::Size).into(),
        }
    }

    fn is_current(&self, line: &Line) -> bool {
        match (self, line) {
            (Self::Styles(styles, current), Line::Style(index)) => styles[*index].style == *current,
            (Self::Fonts(fonts), Line::Font(name)) => fonts.current.as_ref() == Some(name),
            (Self::Sizes(current), Line::Size(size)) => *current == Some(*size),
            _ => false,
        }
    }

    fn row_height(&self) -> f32 {
        if matches!(self, Self::Sizes(_)) {
            row_height(SIZE_ROW_HEIGHT)
        } else {
            row_height(ROW_HEIGHT)
        }
    }

    fn title(&self) -> &'static str {
        match self {
            Self::Styles(..) => "Paragraph styles",
            Self::Fonts(_) => "Fonts",
            Self::Sizes(_) => "Text sizes",
        }
    }
}

impl Chooser {
    pub fn styles(styles: Vec<StyleOffer>, current: StyleRef, cx: &mut Context<Self>) -> Self {
        Self::new(Offered::Styles(styles, current), None, cx)
    }

    pub fn fonts(fonts: FontOffer, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search fonts"));
        Self::new(Offered::Fonts(fonts), Some(search), cx)
    }

    pub fn sizes(current: Option<f64>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let typed =
            cx.new(|cx| InputState::new(window, cx).validate(|text, _| is_part_of_size(text)));
        fill_selected(
            &typed,
            &current.map(written_size).unwrap_or_default(),
            window,
            cx,
        );
        Self::new(Offered::Sizes(current), Some(typed), cx)
    }

    fn new(offered: Offered, typed: Option<Entity<InputState>>, cx: &mut Context<Self>) -> Self {
        let typing = typed.as_ref().map(|typed| {
            cx.subscribe(typed, |chooser, _, event: &InputEvent, cx| match event {
                InputEvent::PressEnter { .. } => chooser.accept(cx),
                InputEvent::Change => chooser.follow_typing(cx),
                _ => {}
            })
        });
        let lines = offered.lines("");
        let selected = lines.iter().position(|line| offered.is_current(line));
        let scroll = UniformListScrollHandle::new();
        if let Some(selected) = selected {
            scroll.scroll_to_item(selected, ScrollStrategy::Center);
        }
        Self {
            offered,
            typed,
            lines,
            selected,
            scroll,
            focus: cx.focus_handle(),
            _typing: typing,
        }
    }

    fn text(&self, cx: &App) -> SharedString {
        let typed = self.typed.as_ref();
        typed
            .map(|typed| typed.read(cx).value())
            .unwrap_or_default()
    }

    fn follow_typing(&mut self, cx: &mut Context<Self>) {
        let text = self.text(cx);
        let selected = if matches!(self.offered, Offered::Sizes(_)) {
            let size = read_size(&text);
            COMMON_SIZES.iter().position(|known| Some(*known) == size)
        } else {
            self.lines = self.offered.lines(&text);
            self.next_from(None, true)
        };
        self.select(selected, cx);
    }

    fn select(&mut self, index: Option<usize>, cx: &mut Context<Self>) {
        self.selected = index;
        if let Some(index) = index.filter(|index| *index < self.rows_in_list()) {
            self.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
        }
        cx.notify();
    }

    fn has_footer(&self) -> bool {
        matches!(self.lines.last(), Some(Line::EditStyles))
    }

    fn rows_in_list(&self) -> usize {
        self.lines.len() - usize::from(self.has_footer())
    }

    fn next_from(&self, index: Option<usize>, is_down: bool) -> Option<usize> {
        let is_choice = |index: &usize| !matches!(self.lines[*index], Line::Header(_));
        match (index, is_down) {
            (None, _) => (0..self.lines.len()).find(is_choice),
            (Some(index), true) => (index + 1..self.lines.len()).find(is_choice),
            (Some(index), false) => (0..index).rev().find(is_choice),
        }
    }

    fn step(&mut self, is_down: bool, count: usize, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.offered, Offered::Sizes(_)) {
            return self.step_size(is_down, window, cx);
        }
        let mut selected = self.selected;
        for _ in 0..count {
            selected = self.next_from(selected, is_down).or(selected);
        }
        self.select(selected, cx);
    }

    fn step_size(&mut self, is_down: bool, window: &mut Window, cx: &mut Context<Self>) {
        let size = read_size(&self.text(cx)).unwrap_or_default();
        let mut sizes = COMMON_SIZES.iter();
        let next = if is_down {
            sizes.position(|known| *known > size)
        } else {
            sizes.rposition(|known| *known < size)
        };
        if let (Some(next), Some(typed)) = (next, &self.typed) {
            fill_selected(typed, &written_size(COMMON_SIZES[next]), window, cx);
            self.select(Some(next), cx);
        }
    }

    fn accept(&self, cx: &mut Context<Self>) {
        if let Offered::Sizes(current) = self.offered {
            let size = read_size(&self.text(cx)).filter(|size| Some(*size) != current);
            cx.emit(size.map_or(ChooserEvent::Dismissed, |size| {
                ChooserEvent::Picked(Picked::Size(size))
            }));
        } else if let Some(selected) = self.selected {
            self.pick(selected, cx);
        }
    }

    fn pick(&self, index: usize, cx: &mut Context<Self>) {
        let picked = match &self.lines[index] {
            Line::Header(_) => return,
            Line::EditStyles => return cx.emit(ChooserEvent::StylesWanted),
            line if self.offered.is_current(line) => None,
            Line::Font(name) => Some(Picked::Font(Arc::clone(name))),
            Line::Size(size) => Some(Picked::Size(*size)),
            Line::Style(index) => match &self.offered {
                Offered::Styles(styles, _) => Some(Picked::Style(styles[*index].style)),
                _ => None,
            },
        };
        cx.emit(picked.map_or(ChooserEvent::Dismissed, ChooserEvent::Picked));
    }

    fn update_style(&self, index: usize, cx: &mut Context<Self>) {
        if let (Some(Line::Style(index)), Offered::Styles(styles, _)) =
            (self.lines.get(index), &self.offered)
            && styles[*index].can_match_text
        {
            cx.emit(ChooserEvent::StyleUpdated(styles[*index].style));
        }
    }

    pub fn highlighted_font(&self) -> Option<Arc<str>> {
        match self.lines.get(self.selected?)? {
            Line::Font(name) => Some(Arc::clone(name)),
            _ => None,
        }
    }

    fn update_button(&self, row: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (Line::Style(index), Offered::Styles(styles, _)) = (&self.lines[row], &self.offered)
        else {
            return None;
        };
        let theme = Theme::of(cx);
        let StyleOffer {
            name,
            can_match_text,
            ..
        } = &styles[*index];
        let hint = format!("Update {name} to match the selected text  (Alt+Enter)");
        let state = if *can_match_text {
            "update"
        } else {
            "matching"
        };
        let selector = format!("{state}-{name}");
        let button = div()
            .id(("update", row))
            .debug_selector(move || selector)
            .role(Role::Button)
            .aria_label(hint.clone())
            .flex_none()
            .size(px(UPDATE_BUTTON))
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme.radius)
            .child(icon("match", UPDATE_ICON, theme.muted));
        let button = if *can_match_text {
            button
                .hover(|style| style.bg(theme.pressed))
                .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
        } else {
            button.opacity(DISABLED_OPACITY)
        };
        let button = button.on_click(cx.listener(move |chooser, _, _, cx| {
            cx.stop_propagation();
            chooser.update_style(row, cx);
        }));
        Some(button.into_any_element())
    }

    fn label(&self, line: &Line) -> SharedString {
        match line {
            Line::Header(title) => (*title).into(),
            Line::EditStyles => "Edit styles…".into(),
            Line::Font(name) => shown_name(name).to_owned().into(),
            Line::Size(size) => written_size(*size).into(),
            Line::Style(index) => match &self.offered {
                Offered::Styles(styles, _) => styles[*index].name.clone().into(),
                _ => SharedString::default(),
            },
        }
    }

    fn row(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::of(cx);
        let line = &self.lines[index];
        let label = self.label(line);
        let height = px(self.offered.row_height());
        if matches!(line, Line::Header(_)) {
            return div()
                .h(height)
                .px(px(8.0))
                .flex()
                .items_end()
                .pb(px(4.0))
                .text_size(small_font_size())
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.muted)
                .child(label)
                .into_any_element();
        }
        let is_selected = self.selected == Some(index);
        let selector = label.clone();
        let is_size = matches!(line, Line::Size(_));
        div()
            .id(("choice", index))
            .debug_selector(move || format!("choice-{selector}"))
            .role(Role::ListBoxOption)
            .aria_label(label.clone())
            .aria_selected(is_selected)
            .when(
                is_selected,
                StatefulInteractiveElement::aria_active_descendant,
            )
            .h(height)
            .w_full()
            .px(px(8.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(space(8.0))
            .when(is_size, Styled::justify_center)
            .rounded(theme.radius)
            .when(is_selected, |row| row.bg(theme.accent_soft))
            .when(!is_selected, |row| row.hover(|style| style.bg(theme.hover)))
            .when(self.offered.is_current(line) && !is_selected, |row| {
                row.text_color(theme.accent)
            })
            .child(self.preview(line, label.clone()))
            .children(self.aside(line, is_selected, label, cx))
            .children(self.update_button(index, cx))
            .on_click(cx.listener(move |chooser, _, _, cx| chooser.pick(index, cx)))
            .into_any_element()
    }

    fn preview(&self, line: &Line, label: SharedString) -> AnyElement {
        let shown = div().min_w_0().truncate();
        match (line, &self.offered) {
            (Line::Font(name), _) => shown
                .font_family(Arc::clone(name))
                .text_size(px(FONT_PREVIEW))
                .child(label)
                .into_any_element(),
            (Line::Style(index), Offered::Styles(styles, _)) => {
                let body = styles[0].look.font_size;
                style_in_its_look(&styles[*index].look, body, label)
            }
            _ => shown.child(label).into_any_element(),
        }
    }

    fn aside(
        &self,
        line: &Line,
        is_selected: bool,
        label: SharedString,
        cx: &App,
    ) -> Option<AnyElement> {
        let theme = Theme::of(cx);
        let text: SharedString = match (line, &self.offered) {
            (Line::Font(_), _) if is_selected => label,
            (Line::Style(index), Offered::Styles(styles, _)) => styles[*index].keys.clone().into(),
            _ => return None,
        };
        let aside = div()
            .flex_none()
            .max_w(px(120.0))
            .truncate()
            .text_size(small_font_size())
            .text_color(theme.detail(is_selected))
            .child(text);
        Some(aside.into_any_element())
    }

    fn footer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let index = self.rows_in_list();
        let label = self.label(self.lines.get(index)?);
        let theme = Theme::of(cx);
        let is_selected = self.selected == Some(index);
        let keys = described("", "editor.styles.edit", cx).trim().to_owned();
        let button = div()
            .id("edit-styles")
            .debug_selector(|| "edit-styles".into())
            .role(Role::Button)
            .aria_label(label.clone())
            .when(
                is_selected,
                StatefulInteractiveElement::aria_active_descendant,
            )
            .h(px(row_height(ROW_HEIGHT)))
            .px(px(8.0))
            .flex()
            .items_center()
            .gap(space(8.0))
            .rounded(theme.radius)
            .when(is_selected, |button| button.bg(theme.accent_soft))
            .when(!is_selected, |button| {
                button.hover(|style| style.bg(theme.hover))
            })
            .child(icon("sliders", FOOTER_ICON, theme.muted))
            .child(div().flex_1().child(label))
            .child(
                div()
                    .text_size(small_font_size())
                    .text_color(theme.detail(is_selected))
                    .child(keys),
            )
            .on_click(cx.listener(move |chooser, _, _, cx| chooser.pick(index, cx)));
        let footer = div()
            .flex_none()
            .pt(px(PADDING))
            .border_t_1()
            .border_color(theme.border)
            .child(button);
        Some(footer.into_any_element())
    }

    fn list(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let count = self.rows_in_list();
        let rows = cx.processor(|chooser: &mut Self, range: Range<usize>, _, cx| {
            let mut rows = Vec::new();
            for index in range {
                rows.push(chooser.row(index, cx));
            }
            rows
        });
        let footer = if self.has_footer() {
            row_height(ROW_HEIGHT) + 2.0 * PADDING + 1.0
        } else {
            0.0
        };
        let room = in_units(room_in(window).height) - ROOM_ABOVE_AND_BELOW - footer;
        let wanted = self.offered.row_height() * count as f32;
        let row = self.offered.row_height();
        div()
            .id("choices")
            .role(Role::ListBox)
            .aria_label(self.offered.title())
            .h(px(wanted.min(TALLEST_LIST).min(room).max(row)))
            .when(count == 0, |list| {
                let theme = Theme::of(cx);
                let nothing = div().p(space(8.0)).text_color(theme.muted);
                list.child(nothing.child("No fonts match"))
            })
            .when(count > 0, |list| {
                list.child(
                    uniform_list("choices-list", count, rows)
                        .track_scroll(&self.scroll)
                        .size_full(),
                )
            })
    }
}

pub fn style_in_its_look(look: &ParagraphLook, body: f64, name: SharedString) -> AnyElement {
    let size = PLAIN_PREVIEW + (look.font_size / body - 1.0) * PREVIEW_GROWTH;
    let size = size.clamp(PREVIEW_SIZES[0], PREVIEW_SIZES[1]) as f32;
    let is_upper_case = look.all_caps || look.small_caps;
    div()
        .flex_1()
        .min_w_0()
        .truncate()
        .font_family(Arc::clone(&look.font_family))
        .text_size(px(size))
        .when(look.bold, |text| text.font_weight(FontWeight::BOLD))
        .when(look.italic, Styled::italic)
        .when(look.underline, Styled::underline)
        .child(if is_upper_case {
            name.to_uppercase().into()
        } else {
            name
        })
        .into_any_element()
}

fn fill_selected(field: &Entity<InputState>, text: &str, window: &mut Window, cx: &mut App) {
    field.update(cx, |field, cx| {
        field.set_value(String::new(), window, cx);
        if !text.is_empty() {
            let all = 0..text.encode_utf16().count();
            field.replace_and_mark_text_in_range(None, text, Some(all), window, cx);
            field.unmark_text(window, cx);
        }
    });
}

impl Focusable for Chooser {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.typed {
            Some(typed) => typed.focus_handle(cx),
            None => self.focus.clone(),
        }
    }
}

impl Render for Chooser {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let is_sizes = matches!(self.offered, Offered::Sizes(_));
        let label = if is_sizes {
            "Text size in points"
        } else {
            "Search fonts"
        };
        let input = self.typed.as_ref().map(|typed| {
            let input = Input::new(typed).aria_label(label);
            let field = field(typed, input, window, cx).min_w_0();
            div()
                .flex()
                .child(field.debug_selector(|| "chooser-field".into()))
        });
        let list = self.list(window, cx);
        let width = match self.offered {
            Offered::Styles(..) => 270.0,
            Offered::Fonts(_) => 300.0,
            Offered::Sizes(_) => 88.0,
        };
        div()
            .id("chooser")
            .debug_selector(|| "chooser".into())
            .role(Role::Dialog)
            .aria_label(self.offered.title())
            .key_context(CONTEXT)
            .when(self.typed.is_none(), |panel| panel.track_focus(&self.focus))
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(ChooserEvent::Dismissed)))
            .on_action(cx.listener(|chooser, _: &Next, window, cx| {
                chooser.step(true, 1, window, cx);
            }))
            .on_action(cx.listener(|chooser, _: &Previous, window, cx| {
                chooser.step(false, 1, window, cx);
            }))
            .on_action(cx.listener(|chooser, _: &PageDown, window, cx| {
                chooser.step(true, PAGE, window, cx);
            }))
            .on_action(cx.listener(|chooser, _: &PageUp, window, cx| {
                chooser.step(false, PAGE, window, cx);
            }))
            .on_action(cx.listener(|chooser, _: &Accept, _, cx| {
                if chooser.typed.is_none() {
                    chooser.accept(cx);
                }
            }))
            .on_action(cx.listener(|chooser, _: &Update, _, cx| {
                if let Some(selected) = chooser.selected {
                    chooser.update_style(selected, cx);
                }
            }))
            .on_action(cx.listener(move |chooser, _: &Leave, _, cx| {
                if is_sizes {
                    chooser.accept(cx);
                } else {
                    cx.emit(ChooserEvent::Dismissed);
                }
            }))
            .on_mouse_down_out(cx.listener(|_, _, _, cx| cx.emit(ChooserEvent::Dismissed)))
            .occlude()
            .w(px(width))
            .p(px(PADDING))
            .flex()
            .flex_col()
            .gap(px(PADDING))
            .rounded(theme.popup_radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popup)
            .shadow_lg()
            .text_size(font_size())
            .text_color(theme.text)
            .children(input)
            .child(list)
            .children(self.footer(cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_read_and_written_in_tenths_of_a_point() {
        for (text, size) in [
            ("13.5", Some(13.5)),
            ("13,5", Some(13.5)),
            ("12 pt", Some(12.0)),
            ("999", Some(400.0)),
            ("1", Some(4.0)),
            ("12.34", Some(12.3)),
            ("", None),
            ("0", None),
            ("1.2.3", None),
        ] {
            assert_eq!(read_size(text), size, "{text}");
        }
        assert_eq!(written_size(13.5), "13.5");
        assert_eq!(written_size(24.0), "24");
    }

    #[test]
    fn fonts_are_listed_once_and_found_by_words() {
        let names = |names: &[&str]| names.iter().map(|name| Arc::from(*name)).collect();
        let fonts = FontOffer {
            current: None,
            title: "FONT OF THE STYLE",
            of_style: "Noto Serif".into(),
            in_project: names(&["Arial", "Noto Serif"]),
            all: names(&["Arial", "DejaVu Sans", "Noto Serif"]),
        };
        let shown = |query: &str| -> Vec<String> {
            let lines = fonts.lines(query).into_iter().map(|line| match line {
                Line::Header(title) => title.to_owned(),
                Line::Font(name) => name.to_string(),
                _ => String::new(),
            });
            lines.collect()
        };
        assert_eq!(
            shown(""),
            [
                "FONT OF THE STYLE",
                "Noto Serif",
                "IN THIS PROJECT",
                "Arial",
                "ALL FONTS",
                "DejaVu Sans"
            ]
        );
        assert_eq!(shown("sans deja"), ["ALL FONTS", "DejaVu Sans"]);
        assert!(shown("nothing").is_empty());
    }
}
