use super::{
    BorderAction, BorderChoice, BorderEdit, COLOR_COMMANDS, EDGE_COMMANDS, EDGES_CONTEXT,
    EdgeCommand, Edges, LINE_COMMANDS, LineKind, PenCommand, Rgb, SharedLook, WIDTH_STEP,
    action_of,
};
use crate::commands::{Run, bindings_in};
use crate::theme::{Theme, field_height, font_size};
use crate::theme::{px, space};
use crate::window::{ColorChooser, ColorEvent, below, button};
use gpui::{
    AnyElement, App, AppContext, Bounds, ClickEvent, Context, Entity, FocusHandle, Focusable,
    InteractiveElement, IntoElement, InvalidKeystrokeError, KeyBinding, MouseButton, ParentElement,
    Pixels, Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Toggled,
    Window, actions, canvas, div, point, prelude::FluentBuilder, rgb, size,
};
use gpui_base::A11yDisabledExt;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::searchable_list::{SearchableListItem, SearchableVec};
use gpui_component::select::{Select, SelectEvent, SelectState};
use gpui_component::tooltip::Tooltip;
use gpui_component::{Icon, IconName, IndexPath, Sizable};
use odist_commands::Place;
use odist_core::ColorChoice;
use std::rc::Rc;

actions!(
    border_picker,
    [
        Next,
        Previous,
        First,
        Last,
        Press,
        PressAdding,
        StepUp,
        StepDown
    ]
);

const WIDTH_CONTEXT: &str = "BorderWidth";
const COLORS_CONTEXT: &str = "BorderColors";
const LABEL_WIDTH: f32 = 112.0;
const EDGE_SIZE: f32 = 30.0;
const EDGE_ICON_SIZE: f32 = 16.0;
const EDGE_LINE: f32 = 2.0;
const WEAK_LINE_OPACITY: f32 = 0.35;
const DISABLED_OPACITY: f32 = 0.4;
const SWATCH_SIZE: f32 = 20.0;
const CODE_WIDTH: f32 = 110.0;
const BELOW_THE_BUTTON: f32 = 32.0;
const LONGEST_CODE: usize = 7;
const MIXED: &str = "Mixed";

pub trait BorderTarget {
    fn look(&self, edges: Edges, cx: &App) -> Option<SharedLook>;
    fn change(&self, edit: BorderEdit, window: &mut Window, cx: &mut App);
}

pub fn bind_keys(cx: &mut App) -> Result<(), InvalidKeystrokeError> {
    cx.bind_keys(bindings_in(Place::BorderEdges, EDGES_CONTEXT, cx)?);
    for context in [EDGES_CONTEXT, COLORS_CONTEXT] {
        cx.bind_keys([
            KeyBinding::new("right", Next, Some(context)),
            KeyBinding::new("down", Next, Some(context)),
            KeyBinding::new("left", Previous, Some(context)),
            KeyBinding::new("up", Previous, Some(context)),
            KeyBinding::new("home", First, Some(context)),
            KeyBinding::new("end", Last, Some(context)),
            KeyBinding::new("enter", Press, Some(context)),
            KeyBinding::new("space", Press, Some(context)),
        ]);
    }
    cx.bind_keys([
        KeyBinding::new("shift-enter", PressAdding, Some(EDGES_CONTEXT)),
        KeyBinding::new("shift-space", PressAdding, Some(EDGES_CONTEXT)),
        KeyBinding::new("up", StepUp, Some(WIDTH_CONTEXT)),
        KeyBinding::new("down", StepDown, Some(WIDTH_CONTEXT)),
    ]);
    Ok(())
}

#[derive(Clone)]
struct KindItem {
    kind: LineKind,
    label: &'static str,
}

impl SearchableListItem for KindItem {
    type Value = LineKind;

    fn title(&self) -> SharedString {
        self.label.into()
    }

    fn value(&self) -> &LineKind {
        &self.kind
    }
}

type Kinds = SearchableVec<KindItem>;

struct Row {
    items: Vec<FocusHandle>,
    current: usize,
}

impl Row {
    fn new(length: usize, cx: &mut App) -> Self {
        Self {
            items: (0..length).map(|_| cx.focus_handle()).collect(),
            current: 0,
        }
    }

    fn go_to(&mut self, index: usize, window: &mut Window, cx: &mut App) {
        if let Some(item) = self.items.get(index) {
            self.current = index;
            item.focus(window, cx);
        }
    }

    fn step(&mut self, forward: bool, window: &mut Window, cx: &mut App) {
        let count = self.items.len();
        let by = if forward { 1 } else { count - 1 };
        self.go_to((self.current + by) % count, window, cx);
    }

    fn stop(&self, index: usize) -> FocusHandle {
        self.items[index].clone().tab_stop(self.current == index)
    }

    fn mark(&mut self, index: usize, window: &mut Window, cx: &mut App) {
        if self.is_focused(window) {
            self.go_to(index, window, cx);
        } else {
            self.current = index;
        }
    }

    fn is_focused(&self, window: &Window) -> bool {
        self.items.iter().any(|item| item.is_focused(window))
    }
}

pub struct BorderPicker {
    target: Rc<dyn BorderTarget>,
    choice: BorderChoice,
    is_enabled: bool,
    edges: Row,
    colors: Row,
    kind: Entity<SelectState<Kinds>>,
    width: Entity<InputState>,
    code: Entity<InputState>,
    more: FocusHandle,
    popup: Option<(Entity<ColorChooser>, Subscription)>,
    _subscriptions: Vec<Subscription>,
}

impl BorderPicker {
    pub fn new(target: Rc<dyn BorderTarget>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let kinds = SearchableVec::new(kind_items().collect::<Vec<_>>());
        let kind = cx.new(|cx| SelectState::new(kinds, None, window, cx));
        let width = cx.new(|cx| {
            InputState::new(window, cx).validate(|text, _| text.chars().all(is_part_of_number))
        });
        let code = cx.new(|cx| {
            InputState::new(window, cx)
                .validate(|text, _| is_part_of_code(text))
                .placeholder("#rrggbb")
        });
        let subscriptions = vec![
            cx.subscribe_in(&kind, window, Self::kind_picked),
            cx.subscribe_in(&width, window, Self::width_edited),
            cx.subscribe_in(&code, window, Self::code_edited),
        ];
        let mut picker = Self {
            target,
            choice: BorderChoice::default(),
            is_enabled: false,
            edges: Row::new(EDGE_COMMANDS.len(), cx),
            colors: Row::new(COLOR_COMMANDS.len(), cx),
            kind,
            width,
            code,
            more: cx.focus_handle(),
            popup: None,
            _subscriptions: subscriptions,
        };
        picker.refresh(window, cx);
        picker
    }

    pub fn focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.edges.go_to(self.edges.current, window, cx);
    }

    pub fn is_enabled(&self) -> bool {
        self.is_enabled
    }

    pub fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let look = self.target.look(self.choice.edges(), cx);
        self.is_enabled = look.is_some();
        self.choice.see(look.unwrap_or_default());
        self.show_kind(window, cx);
        self.show_width(window, cx);
        self.show_code(window, cx);
        if !self.colors.is_focused(window) {
            self.colors.current = self.shown_swatch().unwrap_or(0);
        }
        cx.notify();
    }

    pub fn act(&mut self, action: BorderAction, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_enabled {
            return;
        }
        let edit = self.choice.act(action);
        self.target.change(edit, window, cx);
        self.refresh(window, cx);
    }

    fn run(&mut self, run: &Run, window: &mut Window, cx: &mut Context<Self>) {
        let Some(action) = action_of(&run.command).filter(|_| self.is_enabled) else {
            cx.propagate();
            return;
        };
        let named = |edge: &EdgeCommand| {
            run.command == edge.choose || edge.add.is_some_and(|id| run.command == id)
        };
        if self.edges.is_focused(window)
            && let Some(index) = EDGE_COMMANDS.iter().position(named)
        {
            self.edges.go_to(index, window, cx);
        }
        self.act(action, window, cx);
    }

    fn shown_swatch(&self) -> Option<usize> {
        let color = self.choice.shown_color()?;
        COLOR_COMMANDS
            .iter()
            .position(|swatch| swatch.action == BorderAction::Color(color))
    }

    fn show_kind(&self, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.choice.shown_kind();
        let index = kind_items().position(|item| Some(item.kind) == shown);
        self.kind.update(cx, |kind, cx| {
            kind.set_selected_index(index.map(IndexPath::new), window, cx);
        });
    }

    fn show_width(&self, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.choice.shown_width().map(width_text);
        let placeholder = if shown.is_none() { MIXED } else { "" };
        self.width.update(cx, |field, cx| {
            field.set_placeholder(placeholder, window, cx);
        });
        set_text(&self.width, shown.unwrap_or_default(), window, cx);
    }

    fn show_code(&self, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.choice.shown_color().flatten().map(Rgb::code);
        set_text(&self.code, shown.unwrap_or_default(), window, cx);
    }

    fn kind_picked(
        &mut self,
        _: &Entity<SelectState<Kinds>>,
        event: &SelectEvent<Kinds>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let SelectEvent::Confirm(Some(kind)) = event {
            self.act(BorderAction::Draw(*kind), window, cx);
        }
    }

    fn typed_width(&self, cx: &App) -> Option<f64> {
        let text = self.width.read(cx).value().replace(',', ".");
        text.trim().parse().ok()
    }

    fn width_edited(
        &mut self,
        _: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
            return;
        }
        match self.typed_width(cx) {
            Some(width) if self.choice.shown_width() != Some(width) => {
                self.act(BorderAction::SetWidth(width), window, cx);
            }
            _ => self.show_width(window, cx),
        }
    }

    pub fn accept_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.typed_width(cx);
        if let Some(width) = typed.filter(|width| self.choice.shown_width() != Some(*width)) {
            self.act(BorderAction::SetWidth(width), window, cx);
        }
    }

    fn step_width(&mut self, step: f64, window: &mut Window, cx: &mut Context<Self>) {
        let width = self.typed_width(cx).unwrap_or(self.choice.width());
        self.act(BorderAction::SetWidth(width + step), window, cx);
    }

    fn code_edited(
        &mut self,
        _: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::PressEnter { .. } => {
                if let Some(color) = Rgb::from_code(&self.code.read(cx).value()) {
                    self.act(BorderAction::Color(Some(color)), window, cx);
                }
            }
            InputEvent::Blur => self.show_code(window, cx),
            InputEvent::Change | InputEvent::Focus => {}
        }
    }

    fn switch_popup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.popup.take().is_some() || !self.is_enabled {
            return cx.notify();
        }
        let current = self.choice.shown_color().flatten();
        let current = current.and_then(|color| ColorChoice::from_text(&color.code()));
        let colors = cx.new(|cx| ColorChooser::mixing("Colour", current, window, cx));
        window.focus(&colors.focus_handle(cx), cx);
        let answer = cx.subscribe_in(&colors, window, |picker, _, event, window, cx| {
            picker.popup = None;
            window.focus(&picker.more, cx);
            if let ColorEvent::Picked(Some(color)) = event
                && let Some(color) = Rgb::from_code(&color.text())
            {
                picker.act(BorderAction::Color(Some(color)), window, cx);
            }
            cx.notify();
        });
        self.popup = Some((colors, answer));
        cx.notify();
    }

    fn click_edge(
        &mut self,
        index: usize,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.press_edge(index, event.modifiers().shift, window, cx);
    }

    fn press_edge(
        &mut self,
        index: usize,
        adding: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let edge = &EDGE_COMMANDS[index];
        self.edges.mark(index, window, cx);
        let action = if adding { edge.adding() } else { edge.action };
        self.act(action, window, cx);
    }

    fn press_color(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.colors.mark(index, window, cx);
        self.act(COLOR_COMMANDS[index].action, window, cx);
    }

    fn edge_button(
        &self,
        index: usize,
        edge: &'static EdgeCommand,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = Theme::of(cx);
        let edges = edge.drawn_edges();
        let is_chosen = self.choice.is_chosen(edges);
        let is_marked = is_chosen || self.edges.items[index].is_focused(window);
        div()
            .id(edge.choose)
            .debug_selector(|| edge.choose.into())
            .role(Role::Button)
            .aria_label(edge.label)
            .aria_keyshortcuts(edge.shortcut())
            .when(!edges.is_empty(), |button| {
                button.aria_toggled(Toggled::from(is_chosen))
            })
            .track_focus(&self.edges.stop(index))
            .size(px(EDGE_SIZE))
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme.radius)
            .border_1()
            .border_color(if is_marked {
                theme.accent
            } else {
                theme.border
            })
            .when(is_chosen, |button| button.bg(theme.accent_soft))
            .when(!is_chosen, |button| {
                button.hover(|style| style.bg(theme.hover))
            })
            .tooltip(move |window, cx| {
                Tooltip::new(edge.label)
                    .action(&Run::new(edge.choose), Some(EDGES_CONTEXT))
                    .build(window, cx)
            })
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(move |picker, event, window, cx| {
                picker.click_edge(index, event, window, cx);
            }))
            .child(edge_icon(edges, &theme))
            .into_any_element()
    }

    fn edge_row(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let buttons: Vec<_> = EDGE_COMMANDS
            .iter()
            .enumerate()
            .map(|(index, edge)| self.edge_button(index, edge, window, cx))
            .collect();
        div()
            .id("border-edges")
            .role(Role::Group)
            .aria_label("Edges")
            .key_context(EDGES_CONTEXT)
            .on_action(cx.listener(|picker, _: &Next, window, cx| {
                picker.edges.step(true, window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|picker, _: &Previous, window, cx| {
                picker.edges.step(false, window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|picker, _: &First, window, cx| {
                picker.edges.go_to(0, window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|picker, _: &Last, window, cx| {
                picker.edges.go_to(EDGE_COMMANDS.len() - 1, window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|picker, _: &Press, window, cx| {
                picker.press_edge(picker.edges.current, false, window, cx);
            }))
            .on_action(cx.listener(|picker, _: &PressAdding, window, cx| {
                picker.press_edge(picker.edges.current, true, window, cx);
            }))
            .flex()
            .flex_wrap()
            .gap(space(6.0))
            .children(buttons)
    }

    fn width_field(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = Theme::of(cx);
        let unit = div().text_color(theme.muted).child("pt");
        let input = Input::new(&self.width)
            .role(Role::SpinButton)
            .aria_label("Thickness in points")
            .appearance(false)
            .text_center()
            .disabled(!self.is_enabled)
            .small()
            .text_size(font_size())
            .suffix(unit);
        framed(&self.width, window, cx)
            .key_context(WIDTH_CONTEXT)
            .on_action(cx.listener(|picker, _: &StepUp, window, cx| {
                picker.step_width(WIDTH_STEP, window, cx);
            }))
            .on_action(cx.listener(|picker, _: &StepDown, window, cx| {
                picker.step_width(-WIDTH_STEP, window, cx);
            }))
            .child(self.step_button("Thinner", IconName::Minus, -WIDTH_STEP, cx))
            .child(div().flex_1().min_w_0().child(input))
            .child(self.step_button("Thicker", IconName::Plus, WIDTH_STEP, cx))
    }

    fn step_button(
        &self,
        label: &'static str,
        icon: IconName,
        step: f64,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = Theme::of(cx);
        div()
            .id(label)
            .debug_selector(|| label.into())
            .role(Role::Button)
            .aria_label(label)
            .w(px(24.0))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme.radius)
            .hover(|style| style.bg(theme.hover))
            .child(Icon::new(icon).xsmall().text_color(theme.muted))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(move |picker, _, window, cx| {
                picker.step_width(step, window, cx);
            }))
    }

    fn swatch(
        &self,
        index: usize,
        color: &'static PenCommand,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = Theme::of(cx);
        let is_chosen = self.shown_swatch() == Some(index);
        let is_marked = is_chosen || self.colors.items[index].is_focused(window);
        let button = div()
            .id(color.command)
            .debug_selector(|| color.command.into())
            .role(Role::RadioButton)
            .aria_label(color.label)
            .aria_toggled(Toggled::from(is_chosen))
            .aria_position_in_set(index + 1)
            .aria_size_of_set(COLOR_COMMANDS.len())
            .track_focus(&self.colors.stop(index))
            .size(px(SWATCH_SIZE))
            .rounded(theme.small_radius)
            .border_1()
            .border_color(theme.muted)
            .when(is_marked, |button| {
                button.border_2().border_color(theme.accent)
            })
            .tooltip(move |window, cx| Tooltip::new(color.label).build(window, cx))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(move |picker, _, window, cx| {
                picker.press_color(index, window, cx);
            }));
        match color.action {
            BorderAction::Color(Some(Rgb(code))) => button.bg(rgb(code)),
            _ => button.child(diagonal(theme)),
        }
        .into_any_element()
    }

    fn color_row(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let swatches: Vec<_> = COLOR_COMMANDS
            .iter()
            .enumerate()
            .map(|(index, color)| self.swatch(index, color, window, cx))
            .collect();
        div()
            .id("border-colors")
            .role(Role::RadioGroup)
            .aria_label("Colour")
            .key_context(COLORS_CONTEXT)
            .on_action(cx.listener(|picker, _: &Next, window, cx| {
                picker.colors.step(true, window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|picker, _: &Previous, window, cx| {
                picker.colors.step(false, window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|picker, _: &First, window, cx| {
                picker.colors.go_to(0, window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|picker, _: &Last, window, cx| {
                picker.colors.go_to(COLOR_COMMANDS.len() - 1, window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|picker, _: &Press, window, cx| {
                picker.press_color(picker.colors.current, window, cx);
            }))
            .flex()
            .flex_wrap()
            .gap(px(5.0))
            .children(swatches)
    }
}

impl Render for BorderPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let kind = Select::new(&self.kind)
            .accessibility_label("Line")
            .placeholder(MIXED)
            .disabled(!self.is_enabled)
            .small()
            .h(field_height())
            .bg(theme.control)
            .text_size(font_size());
        let width = self.width_field(window, cx);
        let code = Input::new(&self.code)
            .aria_label("Colour code")
            .appearance(false)
            .disabled(!self.is_enabled)
            .small()
            .text_size(font_size());
        let code = framed(&self.code, window, cx).w(px(CODE_WIDTH)).child(code);
        let popup = self.popup.as_ref();
        let popup = popup.map(|(colors, _)| below(BELOW_THE_BUTTON, colors.clone()));
        let more = div()
            .relative()
            .child(
                button("border-colour-picker", "Picker", &self.more, cx)
                    .on_click(cx.listener(|picker, _, window, cx| picker.switch_popup(window, cx)))
                    .a11y_disabled(!self.is_enabled),
            )
            .children(popup);
        let colors = div()
            .flex()
            .flex_col()
            .gap(space(6.0))
            .child(self.color_row(window, cx))
            .child(div().flex().gap(space(6.0)).child(code).child(more));
        div()
            .id("border-picker")
            .role(Role::Group)
            .aria_label("Borders")
            .on_action(cx.listener(Self::run))
            .flex()
            .flex_col()
            .gap(space(6.0))
            .text_size(font_size())
            .text_color(theme.text)
            .when(!self.is_enabled, |picker| picker.opacity(DISABLED_OPACITY))
            .child(self.edge_row(window, cx))
            .child(field("Line", kind, &theme))
            .child(field("Thickness", width, &theme))
            .child(field("Colour", colors, &theme).items_start())
    }
}

fn kind_items() -> impl Iterator<Item = KindItem> {
    LINE_COMMANDS.iter().map(|line| KindItem {
        kind: match line.action {
            BorderAction::Draw(kind) => kind,
            _ => LineKind::NoLine,
        },
        label: line.label,
    })
}

fn is_part_of_number(letter: char) -> bool {
    letter.is_ascii_digit() || matches!(letter, '.' | ',' | ' ')
}

fn is_part_of_code(text: &str) -> bool {
    let digits = text.strip_prefix('#').unwrap_or(text);
    text.len() <= LONGEST_CODE && digits.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn width_text(width: f64) -> String {
    format!("{width:.2}")
}

fn set_text(field: &Entity<InputState>, text: String, window: &mut Window, cx: &mut App) {
    field.update(cx, |field, cx| {
        if field.value() != text {
            field.set_value(text, window, cx);
        }
    });
}

fn framed(field: &Entity<InputState>, window: &Window, cx: &App) -> gpui::Div {
    let theme = Theme::of(cx);
    let is_focused = field.read(cx).focus_handle(cx).is_focused(window);
    div()
        .flex_none()
        .h(field_height())
        .flex()
        .items_center()
        .rounded(theme.radius)
        .bg(theme.control)
        .border_1()
        .border_color(if is_focused {
            theme.accent
        } else {
            theme.border
        })
}

fn field(label: &'static str, content: impl IntoElement, theme: &Theme) -> gpui::Div {
    let name = div()
        .w(px(LABEL_WIDTH))
        .flex_none()
        .h(field_height())
        .flex()
        .items_center()
        .text_color(theme.muted)
        .child(label);
    div()
        .flex()
        .items_center()
        .gap(space(12.0))
        .child(name)
        .child(div().flex_1().min_w_0().child(content))
}

fn edge_icon(edges: Edges, theme: &Theme) -> impl IntoElement {
    let middle = (f32::from(px(EDGE_ICON_SIZE)) - EDGE_LINE) / 2.0;
    let end = f32::from(px(EDGE_ICON_SIZE)) - EDGE_LINE;
    let theme = *theme;
    let line = move |edge: Edges, position: f32, is_horizontal: bool| {
        let line = div().absolute().bg(if edges.contains(edge) {
            theme.text
        } else {
            theme.muted.opacity(WEAK_LINE_OPACITY)
        });
        if is_horizontal {
            line.left_0().w_full().h(px(EDGE_LINE)).top(px(position))
        } else {
            line.top_0().h_full().w(px(EDGE_LINE)).left(px(position))
        }
    };
    let lines = [
        (Edges::INSIDE_HORIZONTAL, middle, true),
        (Edges::INSIDE_VERTICAL, middle, false),
        (Edges::TOP, 0.0, true),
        (Edges::BOTTOM, end, true),
        (Edges::LEFT, 0.0, false),
        (Edges::RIGHT, end, false),
    ];
    let (strong, weak): (Vec<_>, Vec<_>) = lines
        .into_iter()
        .partition(|(edge, _, _)| edges.contains(*edge));
    div().relative().size(px(EDGE_ICON_SIZE)).children(
        weak.into_iter()
            .chain(strong)
            .map(|(edge, position, is_horizontal)| line(edge, position, is_horizontal)),
    )
}

fn diagonal(theme: Theme) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| paint_diagonal(bounds, theme, window),
    )
    .size_full()
}

fn paint_diagonal(bounds: Bounds<Pixels>, theme: Theme, window: &mut Window) {
    let steps = f32::from(bounds.size.width).round();
    let mut step = 0.0;
    while step < steps {
        let corner = bounds.bottom_left() + point(px(step), px(-step - 1.0));
        let dot = Bounds::new(corner, size(px(1.0), px(1.0)));
        window.paint_quad(gpui::fill(dot, theme.muted));
        step += 1.0;
    }
}
