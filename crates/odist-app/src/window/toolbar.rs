use super::chooser::{Chooser, ChooserEvent, FontOffer, Picked, StyleOffer, written_size};
use super::color_chooser::{ColorChooser, ColorEvent, Swatch};
use super::main_window::MainWindow;
use super::menu_bar::{MenuPlace, below};
use crate::borders::{BorderAction, COLOR_COMMANDS};
use crate::editor::{EditorCommand, EditorView, Formatting, FormattingPlace, Shared, palette};
use crate::files::Project;
use crate::keys::{CommandHost, Keys};
use crate::platform::room_in;
use crate::theme::px;
use crate::theme::{Theme, font_size, small_font_size};
use crate::theme::{in_units, row_height, space};
use gpui::{
    AnyElement, App, AppContext, Context, Div, Entity, FocusHandle, Focusable, FontWeight, Hsla,
    InteractiveElement, IntoElement, MouseButton, ParentElement, Role, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Subscription, Toggled, Window, div, prelude::FluentBuilder,
    rgba, svg,
};
use gpui_component::tooltip::Tooltip;
use odist_commands::{
    COMFORTABLE_PICKER, COMMANDS, ColorTool, Command, Condition, Contents, FIXED_TOOLS, Face,
    LEFT_TOOLS, NARROWEST_PICKER, RIGHT_TOOLS, Shown, TOOL_GROUPS, Tool, ToolButton, ToolGroup,
    ToolbarRoom,
};
use odist_core::{ColorChoice, NamedColor, StyleRef};
use odist_scene::Color;
use odist_text::BUNDLED_SERIF;
use std::borrow::Cow;
use std::sync::Arc;

const HEIGHT: f32 = 46.0;
const BELOW_A_ROW: f32 = 8.0;
const MARGIN: f32 = 10.0;
const GAP: f32 = 4.0;
const BESIDE_THE_SIDES: f32 = 12.0;
const BUTTON: f32 = 30.0;
const WORD: f32 = 46.0;
const ARROW: f32 = 22.0;
const SEPARATOR: f32 = 13.0;
const SIZES: f32 = 90.0;
const WIDEST_PICKER: f32 = 150.0;
const LEAST_PICKER: f32 = 40.0;
const ICON: f32 = 18.0;
const SMALL_ICON: f32 = 14.0;
pub const BELOW_A_TOOL: f32 = BUTTON + 4.0;
const DISABLED_OPACITY: f32 = 0.35;
const APPLIES_STYLE: &str = "editor.style.apply.";
const ROOM_FOR_EXTRAS: f32 = 1200.0;
const EXTRAS: [&str; 2] = ["editor.comment.add", "editor.find"];
const MORE_TOOLS: &str = "view.moreTools.toggle";

enum Popup {
    Chooser(Entity<Chooser>),
    Colors(Entity<ColorChooser>),
}

struct OpenTool {
    contents: Contents,
    popup: Popup,
    _answer: Subscription,
}

#[derive(Default)]
pub struct Toolbar {
    open: Option<OpenTool>,
    shows_more: bool,
    hidden: Vec<&'static ToolGroup>,
    seen: Option<(FormattingPlace, Formatting)>,
}

struct Layout {
    is_stacked: bool,
    left: f32,
    picker: f32,
    first: Vec<&'static ToolGroup>,
}

impl Toolbar {
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    pub fn close(&mut self) {
        self.open = None;
    }

    pub fn has_hidden_tools(&self) -> bool {
        !self.hidden.is_empty()
    }

    pub fn shows_more(&self) -> bool {
        self.shows_more
    }

    pub fn switch_more(&mut self) {
        self.shows_more = !self.shows_more;
    }

    fn see(&mut self, view: Option<&EditorView>) {
        let Some(page) = view.map(EditorView::page) else {
            self.seen = None;
            return;
        };
        let place = page.formatting_place();
        if self.seen.as_ref().is_none_or(|(seen, _)| *seen != place) {
            self.seen = Some((place, page.formatting()));
        }
    }

    pub fn formatting(&self, view: &EditorView) -> Cow<'_, Formatting> {
        let place = view.page().formatting_place();
        match &self.seen {
            Some((seen, formatting)) if *seen == place => Cow::Borrowed(formatting),
            _ => Cow::Owned(view.page().formatting()),
        }
    }

    fn lay_out(
        &mut self,
        width: f32,
        fixed: f32,
        right: f32,
        group_width: impl Fn(&ToolGroup) -> f32,
    ) -> Layout {
        let inner = width - 2.0 * MARGIN;
        let left = width_of(LEFT_TOOLS);
        let room = ToolbarRoom {
            between_sides: inner - left - right - 2.0 * BESIDE_THE_SIDES,
            centred: inner - 2.0 * (right + BESIDE_THE_SIDES),
            fixed_without_pickers: fixed,
            arrow: BUTTON + GAP,
        };
        let rows = room.rows(&group_width);
        if rows.first.is_empty() {
            return self.stack(inner, group_width);
        }
        self.hide(rows.second);
        let arrow = if self.has_hidden_tools() {
            room.arrow
        } else {
            0.0
        };
        let taken = fixed + arrow + rows.first.iter().copied().map(&group_width).sum::<f32>();
        let centred = (room.centred - taken) / 2.0;
        let squeezed = (room.between_sides - taken) / 2.0;
        let picker = centred
            .max(squeezed.min(COMFORTABLE_PICKER))
            .clamp(NARROWEST_PICKER, WIDEST_PICKER)
            .min(squeezed.max(LEAST_PICKER));
        let whole = taken + 2.0 * picker - GAP;
        let rightmost = inner - right - whole - BESIDE_THE_SIDES;
        Layout {
            is_stacked: false,
            left: ((inner - whole) / 2.0)
                .min(rightmost)
                .max(left + BESIDE_THE_SIDES),
            picker,
            first: rows.first,
        }
    }

    fn stack(&mut self, inner: f32, group_width: impl Fn(&ToolGroup) -> f32) -> Layout {
        let (_, pickers) = fixed_tools_by_row();
        let fixed = width_of(pickers);
        let room = ToolbarRoom {
            between_sides: inner,
            centred: inner,
            fixed_without_pickers: fixed,
            arrow: BUTTON + GAP,
        };
        let rows = room.rows(&group_width);
        self.hide(rows.second);
        let arrow = if self.has_hidden_tools() {
            room.arrow
        } else {
            0.0
        };
        let taken = fixed + arrow + rows.first.iter().copied().map(&group_width).sum::<f32>();
        Layout {
            is_stacked: true,
            left: 0.0,
            picker: ((inner - taken) / 2.0).clamp(LEAST_PICKER, WIDEST_PICKER),
            first: rows.first,
        }
    }

    fn hide(&mut self, groups: Vec<&'static ToolGroup>) {
        self.hidden = groups;
        let is_open_hidden = self.open.as_ref().is_some_and(|open| {
            let mut tools = self.hidden.iter().flat_map(|group| group.tools);
            tools.any(|tool| contents_of(tool) == Some(open.contents))
        });
        self.shows_more = (self.shows_more || is_open_hidden) && self.has_hidden_tools();
    }
}

fn fixed_tools_by_row() -> (&'static [Tool], &'static [Tool]) {
    let mut tools = FIXED_TOOLS.iter();
    let last_separator = tools.rposition(|tool| *tool == Tool::Separator);
    let (above, below) = FIXED_TOOLS.split_at(last_separator.unwrap_or(0));
    (above, below.get(1..).unwrap_or_default())
}

fn contents_of(tool: &Tool) -> Option<Contents> {
    match tool {
        Tool::Filled { contents, .. } => Some(*contents),
        Tool::Colors(colors) => Some(colors.contents),
        _ => None,
    }
}

fn width_of(tools: &[Tool]) -> f32 {
    let width = |tool: &Tool| match tool {
        Tool::Separator => SEPARATOR,
        Tool::Button(ToolButton {
            face: Face::Word(_),
            ..
        }) => WORD,
        Tool::Button(_) | Tool::Colors(_) => BUTTON,
        Tool::Options { .. } => ARROW,
        Tool::Filled {
            contents: Contents::TextSizes,
            ..
        } => SIZES,
        Tool::Filled { .. } => 0.0,
    };
    tools.iter().map(|tool| width(tool) + GAP).sum()
}

fn group_width(group: &ToolGroup) -> f32 {
    SEPARATOR + GAP + width_of(group.tools)
}

pub fn icon(name: &str, size: f32, color: Hsla) -> impl IntoElement {
    svg().path(icon_path(name)).size(px(size)).text_color(color)
}

fn icon_path(name: &str) -> String {
    let mut path = String::from("icons/");
    for letter in name.chars() {
        if letter.is_ascii_uppercase() {
            path.push('-');
        }
        path.push(letter.to_ascii_lowercase());
    }
    path + ".svg"
}

fn separator(theme: &Theme) -> AnyElement {
    div()
        .flex_none()
        .mx(px((SEPARATOR - 1.0) / 2.0))
        .w(px(1.0))
        .h(px(18.0))
        .bg(theme.border)
        .into_any_element()
}

pub fn described(title: &str, command: &str, cx: &App) -> String {
    let keys = cx.global::<Keys>().shown_for(command);
    let named = format!("{title}  {keys}").trim_end().to_owned();
    match Command::find(command).and_then(Command::explanation) {
        Some(explanation) => format!("{named}\n{explanation}"),
        None => named,
    }
}

fn style_hint(cx: &App) -> String {
    let keys = cx.global::<Keys>();
    let of = |style: &str| {
        let keys = keys.shown_for(&format!("{APPLIES_STYLE}{style}"));
        (!keys.is_empty()).then_some(keys)
    };
    let title = of("title").map(|keys| format!("{keys} title"));
    let headings = of("heading1").zip(of("heading6"));
    let headings = headings.map(|(first, last)| format!("{first} to {last} headings"));
    let body = of("body").map(|keys| format!("{keys} body"));
    let parts: Vec<String> = [title, headings, body].into_iter().flatten().collect();
    if parts.is_empty() {
        "Paragraph style".to_owned()
    } else {
        format!("Paragraph style  ({})", parts.join(", "))
    }
}

fn color_tool(contents: Contents) -> Option<&'static ColorTool> {
    let mut tools = TOOL_GROUPS.iter().flat_map(|group| group.tools);
    tools.find_map(|tool| match tool {
        Tool::Colors(colors) if colors.contents == contents => Some(colors),
        _ => None,
    })
}

pub fn swatches_for(contents: Contents, has_pages: bool, cx: &App) -> (&'static str, Vec<Swatch>) {
    color_tool(contents).map_or(("", Vec::new()), |tool| {
        (tool.title, swatches(tool, has_pages, cx))
    })
}

pub fn name_of_style(project: &Project, style: StyleRef) -> String {
    match command_of(style) {
        Some(command) => command.title.to_owned(),
        None => project.styles().paragraphs.name(style).unwrap_or_default(),
    }
}

pub fn title_of(command: &'static str) -> &'static str {
    Command::find(command).map_or(command, |known| known.title)
}

pub fn command_of(style: StyleRef) -> Option<&'static Command> {
    COMMANDS.iter().find(|command| {
        command.id.starts_with(APPLIES_STYLE)
            && EditorCommand::called(command.id) == Some(EditorCommand::ApplyStyle(style))
    })
}

pub fn shown_color(color: Color) -> Hsla {
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u32;
    let [red, green, blue] = [color.red, color.green, color.blue].map(channel);
    rgba(red << 24 | green << 16 | blue << 8 | 0xff).into()
}

pub fn color_on_page(contents: Contents, choice: ColorChoice, has_pages: bool, cx: &App) -> Hsla {
    let palette = palette(&Theme::of(cx), has_pages);
    shown_color(match contents {
        Contents::Highlights => palette.highlight(choice),
        _ => palette.text_color(choice),
    })
}

pub fn shading_on_page(choice: ColorChoice, has_pages: bool, cx: &App) -> Hsla {
    shown_color(palette(&Theme::of(cx), has_pages).shading(choice))
}

pub fn shading_swatches(has_pages: bool, cx: &App) -> Vec<Swatch> {
    let swatch = |choice: Option<ColorChoice>, label: String| Swatch {
        choice,
        label,
        shown: choice.map(|choice| shading_on_page(choice, has_pages, cx)),
    };
    let tints = NamedColor::ALL.map(|name| {
        let label = format!("Light {}", name.name());
        swatch(Some(ColorChoice::Named(name)), label)
    });
    let strong = COLOR_COMMANDS
        .iter()
        .filter_map(|color| match color.action {
            BorderAction::Color(Some(exact)) => {
                let choice = ColorChoice::from_text(&exact.code())?;
                Some(swatch(Some(choice), color.label.to_owned()))
            }
            _ => None,
        });
    let none = swatch(None, "No shading".to_owned());
    std::iter::once(none).chain(tints).chain(strong).collect()
}

fn swatches(tool: &ColorTool, has_pages: bool, cx: &App) -> Vec<Swatch> {
    let none = Swatch {
        choice: None,
        label: tool.no_color.to_owned(),
        shown: None,
    };
    let named = NamedColor::ALL.map(|name| {
        let (first, rest) = name.name().split_at(1);
        let choice = ColorChoice::Named(name);
        Swatch {
            choice: Some(choice),
            label: first.to_uppercase() + rest,
            shown: Some(color_on_page(tool.contents, choice, has_pages, cx)),
        }
    });
    std::iter::once(none).chain(named).collect()
}

pub fn frame(
    id: impl Into<SharedString>,
    label: String,
    hint: Option<String>,
    is_enabled: bool,
    is_marked: bool,
    cx: &App,
) -> Stateful<Div> {
    let theme = Theme::of(cx);
    let id = id.into();
    let frame = div()
        .id(id.clone())
        .debug_selector(move || format!("tool-{id}"))
        .role(Role::Button)
        .aria_label(label)
        .relative()
        .flex_none()
        .h(px(row_height(BUTTON)))
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme.radius)
        .when(is_marked, |tool| {
            tool.bg(theme.accent_soft).text_color(theme.accent)
        })
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default());
    if !is_enabled {
        return frame.opacity(DISABLED_OPACITY);
    }
    frame
        .when(!is_marked, |tool| {
            tool.hover(|style| style.bg(theme.hover))
                .active(|style| style.bg(theme.pressed))
        })
        .when_some(hint, |tool, hint| {
            tool.tooltip(move |window, cx| shown_hint(hint.clone()).build(window, cx))
        })
}

fn shown_hint(hint: String) -> Tooltip {
    Tooltip::element(move |_, _| {
        let selector = hint.clone();
        div().debug_selector(|| "hint".into()).child(
            div()
                .debug_selector(move || format!("hint-{selector}"))
                .child(hint.clone()),
        )
    })
}

fn is_extra(tool: &Tool) -> bool {
    matches!(tool, Tool::Button(button) if EXTRAS.contains(&button.command))
}

impl MainWindow {
    pub(super) fn toolbar(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.is_start_shown(cx) {
            return None;
        }
        let theme = Theme::of(cx);
        let view = self.view(cx);
        self.tools.see(view.as_ref().map(|view| view.read(cx)));
        let width = in_units(room_in(window).width);
        let right: Vec<&'static Tool> = RIGHT_TOOLS
            .iter()
            .filter(|tool| self.is_tool_shown(tool, cx))
            .filter(|tool| width >= ROOM_FOR_EXTRAS || !is_extra(tool))
            .collect();
        let right_width = right
            .iter()
            .map(|tool| width_of(std::slice::from_ref(*tool)))
            .sum();
        let fixed = self.shown_tools(FIXED_TOOLS, cx);
        let fixed_width = fixed
            .iter()
            .map(|tool| width_of(std::slice::from_ref(*tool)))
            .sum();
        let of_groups = TOOL_GROUPS.iter().flat_map(|group| group.tools);
        let left_out: Vec<_> = of_groups
            .filter(|tool| !self.is_tool_shown(tool, cx))
            .collect();
        let shown_width = |group: &ToolGroup| {
            let missing = group.tools.iter().filter(|tool| left_out.contains(tool));
            let missing = missing.map(|tool| width_of(std::slice::from_ref(tool)));
            group_width(group) - missing.sum::<f32>()
        };
        let layout = self
            .tools
            .lay_out(width, fixed_width, right_width, shown_width);
        let row = || {
            div()
                .absolute()
                .top_0()
                .h_full()
                .flex()
                .items_center()
                .gap(px(GAP))
        };
        let left = self.tools_in(LEFT_TOOLS.iter(), &layout, cx);
        let right = self.tools_in(right, &layout, cx);
        let (above, below) = fixed_tools_by_row();
        let above = self.shown_tools(above, cx);
        let in_middle = if layout.is_stacked {
            below.iter().collect()
        } else {
            fixed
        };
        let mut middle = self.tools_in(in_middle, &layout, cx);
        for group in &layout.first {
            middle.push(self.group(group, &layout, cx));
        }
        if self.tools.has_hidden_tools() {
            middle.push(self.more_button(cx));
        }
        let lower_row = || {
            div()
                .px(px(MARGIN))
                .pb(space(BELOW_A_ROW))
                .flex()
                .justify_center()
                .gap(px(GAP))
        };
        let first = div().h(px(row_height(HEIGHT))).mx(px(MARGIN));
        let rows = if layout.is_stacked {
            let part = || div().flex_none().flex().items_center().gap(px(GAP));
            let above = self.tools_in(above, &layout, cx);
            let first = first
                .flex()
                .items_center()
                .justify_between()
                .child(part().children(left))
                .child(part().children(above))
                .child(part().children(right));
            let text_tools = lower_row()
                .debug_selector(|| "text-tools".into())
                .children(middle);
            vec![first, text_tools]
        } else {
            vec![
                first
                    .relative()
                    .child(row().left_0().children(left))
                    .child(row().left(px(layout.left)).children(middle))
                    .child(row().right_0().children(right)),
            ]
        };
        let hidden = self.tools.hidden.clone();
        let more = self.tools.shows_more.then(|| {
            let mut groups = Vec::new();
            for group in hidden {
                groups.push(self.group(group, &layout, cx));
            }
            lower_row()
                .debug_selector(|| "more-tools".into())
                .flex_wrap()
                .children(groups)
        });
        let bar = div()
            .id("toolbar")
            .debug_selector(|| "toolbar".into())
            .role(Role::Toolbar)
            .aria_label("Tools")
            .flex_none()
            .bg(theme.bar_fill())
            .border_b_1()
            .border_color(theme.border)
            .children(rows)
            .children(more);
        Some(bar.into_any_element())
    }

    fn shown_tools(&self, tools: &'static [Tool], cx: &App) -> Vec<&'static Tool> {
        let shown = tools.iter().filter(|tool| self.is_tool_shown(tool, cx));
        let mut shown: Vec<_> = shown.collect();
        let is_separator = |tool: &Tool| matches!(tool, Tool::Separator);
        shown.dedup_by(|tool, before| is_separator(tool) && is_separator(before));
        if shown.last().is_some_and(|last| is_separator(last)) {
            shown.pop();
        }
        shown
    }

    fn is_tool_shown(&self, tool: &Tool, cx: &App) -> bool {
        let shown = match tool {
            Tool::Button(ToolButton {
                shown: Some(shown), ..
            }) => shown,
            Tool::Options { shown, .. } => shown,
            _ => return true,
        };
        let holds = |condition: &Condition| match condition {
            Condition::HasVim => self.offers_vim(cx),
            Condition::HasReview => self.offers_review(cx),
            Condition::HasRevisions => self.offers_revisions(cx),
            Condition::HasTtrpg => self.offers_ttrpg(cx),
            Condition::HasTags => self.offers_tags(cx),
            Condition::HasExtensionBlocks => self.has_extension_blocks(cx),
            _ => false,
        };
        match shown {
            Shown::When(condition) => holds(condition),
            Shown::Unless(condition) => !holds(condition),
        }
    }

    fn tools_in(
        &self,
        tools: impl IntoIterator<Item = &'static Tool>,
        layout: &Layout,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut shown = Vec::new();
        for tool in tools {
            shown.push(self.tool(tool, layout, cx));
        }
        shown
    }

    fn group(&self, group: &ToolGroup, layout: &Layout, cx: &mut Context<Self>) -> AnyElement {
        let tools = self.tools_in(self.shown_tools(group.tools, cx), layout, cx);
        div()
            .debug_selector(|| group.name.into())
            .flex_none()
            .flex()
            .items_center()
            .gap(px(GAP))
            .child(separator(&Theme::of(cx)))
            .children(tools)
            .into_any_element()
    }

    fn tool(&self, tool: &'static Tool, layout: &Layout, cx: &mut Context<Self>) -> AnyElement {
        match tool {
            Tool::Separator => separator(&Theme::of(cx)),
            Tool::Button(button) => self.command_button(button, cx),
            Tool::Options { hint, .. } => self.options_button(hint, cx),
            Tool::Filled { contents, command } => {
                self.filled(*contents, command, layout.picker, cx)
            }
            Tool::Colors(colors) => self.color_button(colors, cx),
        }
    }

    fn command_button(&self, button: &ToolButton, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::of(cx);
        let id = button.command;
        let command = Command::find(id);
        let is_enabled = command.is_some_and(|command| self.can_run(command, cx));
        let is_on = command.is_some_and(|command| is_enabled && self.is_on(command, cx));
        let is_marked = button.is_switch && is_on;
        let color = if is_marked { theme.accent } else { theme.text };
        let (width, face) = match button.face {
            Face::Icon(name) => (BUTTON, icon(name, ICON, color).into_any_element()),
            Face::IconBySwitch { on, off } => {
                let name = if is_on { on } else { off };
                (BUTTON, icon(name, ICON, color).into_any_element())
            }
            Face::Letters { text, bold, italic } => (
                BUTTON,
                div()
                    .font_family(BUNDLED_SERIF)
                    .text_size(px(16.0))
                    .when(bold, |face| face.font_weight(FontWeight::BOLD))
                    .when(italic, Styled::italic)
                    .child(text)
                    .into_any_element(),
            ),
            Face::Word(text) => (WORD, text.into_any_element()),
        };
        let title = title_of(id);
        let hint = described(title, id, cx);
        frame(id, title.to_owned(), Some(hint), is_enabled, is_marked, cx)
            .when(button.is_switch, |tool| {
                tool.aria_toggled(Toggled::from(is_on))
            })
            .w(px(width))
            .child(face)
            .when(is_enabled, |tool| {
                tool.on_click(cx.listener(move |main, _, window, cx| {
                    if let Some(command) = command.filter(|command| main.can_run(command, cx)) {
                        main.run_command(command, window, cx);
                    }
                }))
            })
            .into_any_element()
    }

    fn options_button(&self, hint: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::of(cx);
        let popup = self.menu_popup(MenuPlace::EditorOptions, BELOW_A_TOOL);
        let is_open = popup.is_some();
        frame(
            "editorOptions",
            hint.to_owned(),
            (!is_open).then(|| hint.to_owned()),
            true,
            is_open,
            cx,
        )
        .aria_expanded(is_open)
        .w(px(ARROW))
        .child(icon("chevronDown", SMALL_ICON, theme.text))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|main, _, window, cx| {
                main.switch_menu(MenuPlace::EditorOptions, window, cx);
            }),
        )
        .children(popup)
        .into_any_element()
    }

    fn more_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::of(cx);
        let is_open = self.tools.shows_more;
        let (name, hint) = if is_open {
            ("chevronUp", "Hide the other tools")
        } else {
            ("chevronDown", "More tools")
        };
        frame(
            MORE_TOOLS,
            hint.into(),
            Some(hint.into()),
            true,
            is_open,
            cx,
        )
        .aria_expanded(is_open)
        .w(px(BUTTON))
        .child(icon(name, ICON, theme.text))
        .on_click(cx.listener(|main, _, _, cx| {
            main.tools.switch_more();
            cx.notify();
        }))
        .into_any_element()
    }

    fn popup_of(&self, contents: Contents) -> Option<AnyElement> {
        let open = self.tools.open.as_ref();
        let open = open.filter(|open| open.contents == contents)?;
        let top = if contents == Contents::TextSizes {
            0.0
        } else {
            BELOW_A_TOOL
        };
        Some(match &open.popup {
            Popup::Chooser(chooser) => below(top, chooser.clone()),
            Popup::Colors(colors) => below(top, colors.clone()),
        })
    }

    pub(super) fn loose_tool(&self, from_left: f32) -> Option<AnyElement> {
        let popup = self.popup_of(self.tools.open.as_ref()?.contents)?;
        let place = div()
            .absolute()
            .top_0()
            .left(px(from_left + BELOW_A_TOOL))
            .child(popup);
        Some(place.into_any_element())
    }

    fn hint_while_closed(&self, contents: Contents, hint: String) -> Option<String> {
        let open = self.tools.open.as_ref();
        open.is_none_or(|open| open.contents != contents)
            .then_some(hint)
    }

    fn opener(
        &self,
        tool: Stateful<Div>,
        contents: Contents,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let popup = self.popup_of(contents);
        let has_chapter = self.view(cx).is_some();
        tool.aria_expanded(popup.is_some())
            .when(has_chapter, |tool| {
                tool.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |main, _, window, cx| {
                        main.switch_tool(contents, window, cx);
                    }),
                )
            })
            .children(popup)
            .into_any_element()
    }

    fn filled(
        &self,
        contents: Contents,
        command: &'static str,
        picker: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = Theme::of(cx);
        let view = self.view(cx);
        let formatting = view
            .as_ref()
            .map(|view| self.tools.formatting(view.read(cx)));
        let formatting = formatting.as_deref();
        let (id, title, text, width) = match contents {
            Contents::Fonts => (
                "fonts",
                title_of(command),
                formatting.map(|now| match &now.font {
                    Some(font) => font.to_string(),
                    None => "Mixed fonts".into(),
                }),
                picker,
            ),
            Contents::TextSizes => (
                "sizes",
                title_of(command),
                formatting.map(|now| now.size.map(written_size).unwrap_or_default()),
                SIZES,
            ),
            _ => (
                "styles",
                "Paragraph style",
                formatting.map(|now| self.style_name(now.style, cx)),
                picker,
            ),
        };
        let font = formatting.and_then(|now| now.font.clone());
        let font = font.filter(|_| contents == Contents::Fonts);
        let is_mixed = contents == Contents::Fonts && font.is_none();
        let is_size = contents == Contents::TextSizes;
        let text = SharedString::from(text.unwrap_or_default());
        let label = format!("{title}: {text}");
        let hint = if contents == Contents::ParagraphStyles {
            style_hint(cx)
        } else {
            described(title, command_for_opening(contents), cx)
        };
        let selector = text.clone();
        let tool = frame(
            id,
            label,
            self.hint_while_closed(contents, hint),
            view.is_some(),
            false,
            cx,
        )
        .w(px(width))
        .pl(px(9.0))
        .pr(px(7.0))
        .gap(px(4.0))
        .border_1()
        .border_color(theme.border)
        .bg(theme.control)
        .child(
            div()
                .debug_selector(move || format!("shown-{id}-{selector}"))
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(font_size())
                .when(is_size, Styled::text_right)
                .when(is_mixed, |shown| shown.text_color(theme.muted))
                .when_some(font, Styled::font_family)
                .child(text),
        )
        .when(is_size, |tool| {
            tool.child(
                div()
                    .text_size(small_font_size())
                    .text_color(theme.muted)
                    .child("pt"),
            )
        })
        .child(icon("chevronDown", SMALL_ICON, theme.muted));
        self.opener(tool, contents, cx)
    }

    fn color_button(&self, tool: &'static ColorTool, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::of(cx);
        let contents = tool.contents;
        let has_pages = !self.project().read(cx).page_setup().pageless;
        let view = self.view(cx);
        let shown = view.as_ref().and_then(|view| {
            let formatting = self.tools.formatting(view.read(cx));
            match shared_color(&formatting, contents) {
                Shared::Every(choice) => Some(color_on_page(contents, choice, has_pages, cx)),
                _ => None,
            }
        });
        let id = match contents {
            Contents::Highlights => "highlights",
            _ => "text-colors",
        };
        let hint = described(tool.title, command_for_opening(contents), cx);
        let bar = div()
            .absolute()
            .bottom(px(4.0))
            .left(px((BUTTON - 16.0) / 2.0))
            .w(px(16.0))
            .h(px(4.0))
            .rounded(px(1.0))
            .map(|bar| match shown {
                Some(color) => bar.bg(color),
                None => bar.border_1().border_color(theme.muted),
            });
        let is_open = self.popup_of(contents).is_some();
        let tool = frame(
            id,
            tool.title.into(),
            self.hint_while_closed(contents, hint),
            view.is_some(),
            is_open,
            cx,
        )
        .w(px(BUTTON))
        .child(
            div()
                .pb(px(5.0))
                .font_family(BUNDLED_SERIF)
                .text_size(px(15.0))
                .child(tool.letter),
        )
        .child(bar);
        self.opener(tool, contents, cx)
    }

    fn style_name(&self, style: StyleRef, cx: &App) -> String {
        name_of_style(self.project().read(cx), style)
    }

    fn switch_tool(&mut self, contents: Contents, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.tools.open.as_ref();
        if open.is_some_and(|open| open.contents == contents) {
            self.settle_focus(window, cx);
        } else {
            self.open_tool(contents, window, cx);
        }
    }

    pub(super) fn open_tool(
        &mut self,
        contents: Contents,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(view) = self.view(cx) else {
            return;
        };
        self.settle_focus(window, cx);
        let formatting = self.tools.formatting(view.read(cx)).into_owned();
        let color_tool = color_tool(contents);
        let (popup, focus, answer) = if let Some(tool) = color_tool {
            let current = match shared_color(&formatting, contents) {
                Shared::Every(choice) => Some(choice),
                _ => None,
            };
            let has_pages = !self.project().read(cx).page_setup().pageless;
            let swatches = swatches(tool, has_pages, cx);
            let colors = cx.new(|cx| ColorChooser::new(tool.title, swatches, current, window, cx));
            let answer = cx.subscribe_in(&colors, window, move |main, _, event, window, cx| {
                main.hear_color(contents, event, window, cx);
            });
            let focus: FocusHandle = colors.focus_handle(cx);
            (Popup::Colors(colors), focus, answer)
        } else {
            let chooser = match contents {
                Contents::Fonts => {
                    let of_style = Arc::clone(&formatting.font_of_style);
                    let fonts = FontOffer::of(
                        self.project().read(cx),
                        Some(view.read(cx).page()),
                        (formatting.font.clone(), of_style),
                    );
                    cx.new(|cx| Chooser::fonts(fonts, window, cx))
                }
                Contents::TextSizes => cx.new(|cx| Chooser::sizes(formatting.size, window, cx)),
                _ => {
                    let styles = self.style_offers(cx);
                    cx.new(|cx| Chooser::styles(styles, formatting.style, cx))
                }
            };
            let answer = cx.subscribe_in(&chooser, window, |main, _, event, window, cx| {
                main.hear_chooser(event, window, cx);
            });
            let focus = chooser.focus_handle(cx);
            (Popup::Chooser(chooser), focus, answer)
        };
        self.tools.open = Some(OpenTool {
            contents,
            popup,
            _answer: answer,
        });
        window.focus(&focus, cx);
        cx.notify();
    }

    fn style_offers(&self, cx: &App) -> Vec<StyleOffer> {
        let project = self.project().read(cx);
        let view = self.view(cx);
        let selected = view.and_then(|view| view.read(cx).page().selected_look());
        let can_change = project.can_change_look() && selected.is_some();
        let styles = project.styles().paragraphs.keys();
        let styles = styles.filter(|style| !style.is_of_contents());
        let offers = styles.map(|style| StyleOffer {
            style,
            name: self.style_name(style, cx),
            keys: command_of(style).map_or_else(String::new, |command| {
                cx.global::<Keys>().shown_for(command.id)
            }),
            look: project.resolved_styles().paragraph(style).clone(),
            can_match_text: can_change
                && selected.as_ref() != Some(project.resolved_styles().paragraph(style)),
        });
        offers.collect()
    }

    fn hear_chooser(&mut self, event: &ChooserEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.settle_focus(window, cx);
        match event {
            ChooserEvent::StyleUpdated(style) => return self.update_style(*style, window, cx),
            ChooserEvent::StylesWanted => return self.show_styles_at_caret(window, cx),
            _ => {}
        }
        let (ChooserEvent::Picked(picked), Some(view)) = (event, self.view(cx)) else {
            return;
        };
        view.update(cx, |view, cx| {
            view.format(window, cx, |page| match picked {
                Picked::Style(style) => page.run(EditorCommand::ApplyStyle(*style)),
                Picked::Font(family) => page.set_font(family),
                Picked::Size(points) => page.set_text_size(*points),
            });
        });
    }

    fn hear_color(
        &mut self,
        contents: Contents,
        event: &ColorEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settle_focus(window, cx);
        let (ColorEvent::Picked(color), Some(view)) = (event, self.view(cx)) else {
            return;
        };
        view.update(cx, |view, cx| {
            view.format(window, cx, |page| match contents {
                Contents::Highlights => page.set_highlight(*color),
                _ => page.set_color(*color),
            });
        });
    }
}

fn shared_color(formatting: &Formatting, contents: Contents) -> Shared<ColorChoice> {
    match contents {
        Contents::Highlights => formatting.highlight,
        _ => formatting.color,
    }
}

const fn command_for_opening(contents: Contents) -> &'static str {
    match contents {
        Contents::ParagraphStyles => "editor.style.choose",
        Contents::Fonts => "editor.format.font",
        Contents::TextSizes => "editor.format.size",
        Contents::TextColors => "editor.format.color.choose",
        Contents::Highlights => "editor.format.highlight.choose",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::Assets;
    use crate::window::SMALLEST_WIDTH;
    use gpui::AssetSource;

    #[test]
    fn every_tool_has_its_picture() {
        let groups = TOOL_GROUPS.iter().flat_map(|group| group.tools);
        let tools = LEFT_TOOLS.iter().chain(FIXED_TOOLS).chain(RIGHT_TOOLS);
        for tool in tools.chain(groups) {
            let Tool::Button(button) = tool else {
                continue;
            };
            let names = match button.face {
                Face::Icon(name) => vec![name],
                Face::IconBySwitch { on, off } => vec![on, off],
                _ => Vec::new(),
            };
            for name in names {
                assert!(Assets.load(&icon_path(name)).unwrap().is_some(), "{name}");
            }
        }
    }

    #[test]
    fn the_tools_never_overlap_and_appear_as_the_window_grows() {
        let right = width_of(RIGHT_TOOLS);
        let mut shown = 0;
        let mut was_stacked = true;
        for wider in 0..1600u16 {
            let width = SMALLEST_WIDTH + f32::from(wider);
            let mut toolbar = Toolbar::default();
            let layout = toolbar.lay_out(width, width_of(FIXED_TOOLS), right, group_width);
            assert!(was_stacked || !layout.is_stacked, "{width}");
            if was_stacked == layout.is_stacked {
                assert!(layout.first.len() >= shown, "{width}");
            }
            was_stacked = layout.is_stacked;
            assert!(!layout.first.is_empty());
            shown = layout.first.len();
            let groups: f32 = layout.first.iter().copied().map(group_width).sum();
            let arrow = f32::from(u8::from(toolbar.has_hidden_tools())) * (BUTTON + GAP);
            let (_, pickers) = fixed_tools_by_row();
            let (fixed, room) = if layout.is_stacked {
                (pickers, width - 2.0 * MARGIN)
            } else {
                (FIXED_TOOLS, width - 2.0 * MARGIN - right)
            };
            let whole = width_of(fixed) + groups + arrow + 2.0 * layout.picker - GAP;
            let end = layout.left + whole;
            assert!(end <= room, "{width}: {end}");
            assert_eq!(shown < TOOL_GROUPS.len(), toolbar.has_hidden_tools());
        }
        assert_eq!(shown, TOOL_GROUPS.len());
    }
}
