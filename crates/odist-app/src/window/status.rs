use super::commands::WindowCommand;
use super::languages::LanguageOf;
use super::main_window::MainWindow;
use super::vim::VimStatus;
use super::word_count::CountText;
use crate::editor::{Aids, CaretPage, Zoom};
use crate::files::{Chapter, SaveState};
use crate::keys::Keys;
use crate::theme::{SAVED, Theme, small_font_size};
use crate::theme::{px, row_height, space};
use gpui::{
    AnyElement, App, ClickEvent, Context, Div, Entity, FontWeight, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Role, SharedString, Stateful, StatefulInteractiveElement, Styled,
    Toggled, div, prelude::FluentBuilder, rgb, svg,
};
use gpui_component::tooltip::Tooltip;
use odist_commands::Command;
use odist_workspace::{LARGEST_ZOOM, SMALLEST_ZOOM, Switch, language_name};

const HEIGHT: f32 = 28.0;
const CONTROL_SIZE: f32 = 22.0;
const PERCENTAGE_WIDTH: f32 = 38.0;
const ICON_SIZE: f32 = 14.0;
const SPACE_BESIDE_ZOOM: f32 = 24.0;
const DISABLED_OPACITY: f32 = 0.4;
const DOT_SIZE: f32 = 6.0;
const CHECKPOINT: &str = "Checkpoint saved";

pub struct Told {
    pub vim: Option<VimStatus>,
    pub styles: String,
    pub extensions: Vec<String>,
    pub words: Option<CountText>,
    pub language: Option<String>,
    pub exporting: Option<SharedString>,
}

pub fn status_bar(
    chapter: &Entity<Chapter>,
    told: Told,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement + use<> {
    let view = chapter.read(cx).view().clone();
    let page = view.update(cx, |view, _| view.page_of_caret());
    let theme = Theme::of(cx);
    let zoom = view.read(cx).worn::<Zoom>(cx);
    let is_facing = view.read(cx).worn::<Aids>(cx).shows_facing_pages;
    let has_pages = chapter.read(cx).view().read(cx).page().paper().is_some();
    let state = chapter.read(cx).state();
    let state_name = if chapter.read(cx).has_reached_checkpoint() {
        CHECKPOINT
    } else {
        state_text(&state)
    };
    div()
        .id("status-bar")
        .role(Role::Group)
        .aria_label("Status")
        .h(px(row_height(HEIGHT)))
        .flex_none()
        .px(px(12.0))
        .flex()
        .items_center()
        .gap(space(12.0))
        .border_t_1()
        .border_color(theme.border)
        .bg(theme.bar_fill())
        .text_size(small_font_size())
        .text_color(theme.muted)
        .child(
            side()
                .flex()
                .items_center()
                .gap(space(10.0))
                .children(told.vim.into_iter().flat_map(|vim| vim_part(vim, cx)))
                .child(label("styles", told.styles).min_w_0().truncate())
                .children(page.map(page_label))
                .children(told.exporting.map(|status| {
                    label("export-status", status.to_string())
                        .min_w_0()
                        .truncate()
                })),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(SPACE_BESIDE_ZOOM))
                .children(has_pages.then(|| facing_pages_button(is_facing, cx)))
                .child(zoom_controls(zoom, cx))
                .children(has_pages.then(|| fit_width_button(cx))),
        )
        .child(
            side()
                .flex()
                .items_center()
                .justify_end()
                .gap(space(10.0))
                .children(told.language.map(|tag| language_button(&tag, cx)))
                .children(
                    told.extensions
                        .into_iter()
                        .enumerate()
                        .map(|(place, text)| extension_status(place, text).min_w_0().truncate()),
                )
                .children(told.words.map(counts))
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(space(6.0))
                        .child(state_dot(&state, cx))
                        .child(label("save-state", state_name.to_owned())),
                ),
        )
}

fn page_label(place: CaretPage) -> impl IntoElement {
    let text = format!("Page {} of {}", place.number, place.count);
    label("page", text).flex_none()
}

fn state_dot(state: &SaveState, cx: &App) -> impl IntoElement + use<> {
    let (name, color) = match state {
        SaveState::Saved => ("dot-saved", rgb(SAVED).into()),
        SaveState::Saving => ("dot-saving", Theme::of(cx).muted),
        SaveState::OnThisComputerOnly | SaveState::Gone | SaveState::NotSaved(_) => {
            ("dot-failed", Theme::of(cx).failed)
        }
    };
    div()
        .debug_selector(move || name.into())
        .size(px(DOT_SIZE))
        .rounded_full()
        .bg(color)
}

fn vim_part(vim: VimStatus, cx: &App) -> Vec<AnyElement> {
    let theme = Theme::of(cx);
    let (paper, ink) = if vim.is_typing {
        (theme.accent, theme.accent_text)
    } else {
        (theme.accent_soft, theme.accent)
    };
    let mode = div()
        .flex_none()
        .px(px(7.0))
        .rounded(theme.radius)
        .bg(paper)
        .text_color(ink)
        .font_weight(FontWeight::SEMIBOLD)
        .child(label("vim-mode", vim.mode.to_owned()));
    let text = (!vim.text.is_empty()).then(|| {
        div()
            .text_color(theme.text)
            .child(label("vim-status", vim.text))
            .into_any_element()
    });
    [mode.into_any_element()].into_iter().chain(text).collect()
}

fn counts(words: CountText) -> impl IntoElement {
    let details = words.details;
    let described = format!("{}. {}", words.summary, details.join(". "));
    label("words", words.summary)
        .flex_none()
        .aria_label(described)
        .tooltip(move |window, cx| shown_details(details.clone()).build(window, cx))
}

fn shown_details(details: Vec<String>) -> Tooltip {
    Tooltip::element(move |_, _| {
        let lines = details.iter().cloned().map(|line| {
            let selector = line.clone();
            div().debug_selector(move || selector).child(line)
        });
        div().flex().flex_col().children(lines)
    })
}

fn side() -> Div {
    div().flex_1().min_w_0().truncate()
}

fn zoom_controls(Zoom(zoom): Zoom, cx: &mut Context<MainWindow>) -> impl IntoElement + use<> {
    let percentage = format!("{:.0}%", zoom * 100.0);
    let shown = percentage.clone();
    let steps = [
        control(
            "view.zoomOut",
            WindowCommand::ZoomOut,
            zoom > SMALLEST_ZOOM,
            icon("icons/minus.svg", cx),
            cx,
        ),
        control(
            "view.zoomReset",
            WindowCommand::ActualSize,
            true,
            div()
                .debug_selector(move || shown)
                .w(px(PERCENTAGE_WIDTH))
                .text_center()
                .child(percentage)
                .into_any_element(),
            cx,
        ),
        control(
            "view.zoomIn",
            WindowCommand::ZoomIn,
            zoom < LARGEST_ZOOM,
            icon("icons/plus.svg", cx),
            cx,
        ),
    ];
    div().flex().flex_none().items_center().children(steps)
}

fn fit_width_button(cx: &mut Context<MainWindow>) -> AnyElement {
    control(
        "view.zoomFitWidth",
        WindowCommand::FitWidth,
        true,
        icon("icons/fit-width.svg", cx),
        cx,
    )
}

fn facing_pages_button(is_on: bool, cx: &mut Context<MainWindow>) -> AnyElement {
    let theme = Theme::of(cx);
    let color = if is_on { theme.accent } else { theme.muted };
    let icon = svg()
        .path("icons/facing-pages.svg")
        .size(px(ICON_SIZE))
        .text_color(color);
    let button = named_control("view.facingPages.toggle", cx)
        .aria_toggled(Toggled::from(is_on))
        .when(is_on, |button| button.bg(theme.accent_soft))
        .child(icon);
    working(
        button,
        "view.facingPages.toggle",
        WindowCommand::Turn(Switch::FacingPages),
        cx,
    )
}

fn language_button(tag: &str, cx: &mut Context<MainWindow>) -> AnyElement {
    let name = language_name(tag);
    let selector = format!("language-{name}");
    let shown = div()
        .debug_selector(move || selector)
        .px(px(5.0))
        .child(name)
        .into_any_element();
    control(
        "workspace.language",
        WindowCommand::ShowLanguages(LanguageOf::Project),
        true,
        shown,
        cx,
    )
}

fn icon(path: &'static str, cx: &App) -> AnyElement {
    svg()
        .path(path)
        .size(px(ICON_SIZE))
        .text_color(Theme::of(cx).muted)
        .into_any_element()
}

fn control(
    id: &'static str,
    command: WindowCommand,
    is_enabled: bool,
    content: AnyElement,
    cx: &mut Context<MainWindow>,
) -> AnyElement {
    let button = named_control(id, cx).child(content);
    if is_enabled {
        working(button, id, command, cx)
    } else {
        button.opacity(DISABLED_OPACITY).into_any_element()
    }
}

fn title_and_keys(id: &'static str, cx: &App) -> (&'static str, String) {
    let title = Command::find(id).map_or(id, |command| command.title);
    (title, cx.global::<Keys>().shown_for(id))
}

fn named_control(id: &'static str, cx: &App) -> Stateful<Div> {
    let (title, keys) = title_and_keys(id, cx);
    div()
        .id(id)
        .debug_selector(move || id.into())
        .role(Role::Button)
        .aria_label(title)
        .aria_keyshortcuts(keys)
        .h(px(CONTROL_SIZE))
        .min_w(px(CONTROL_SIZE))
        .flex()
        .items_center()
        .justify_center()
        .rounded(Theme::of(cx).radius)
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
}

fn working(
    button: Stateful<Div>,
    id: &'static str,
    command: WindowCommand,
    cx: &mut Context<MainWindow>,
) -> AnyElement {
    let theme = Theme::of(cx);
    let (title, keys) = title_and_keys(id, cx);
    let described = format!("{title}  {keys}").trim_end().to_owned();
    button
        .hover(|style| style.bg(theme.hover))
        .active(|style| style.bg(theme.pressed))
        .tooltip(move |window, cx| Tooltip::new(described.clone()).build(window, cx))
        .on_click(cx.listener(move |main, _: &ClickEvent, window, cx| {
            main.run_in_window(command, window, cx);
        }))
        .into_any_element()
}

fn extension_status(place: usize, text: String) -> Stateful<Div> {
    let selector = format!("status-{text}");
    div()
        .id(("extension-status", place))
        .debug_selector(move || selector)
        .role(Role::Label)
        .aria_label(text.clone())
        .child(text)
}

fn label(id: &'static str, text: String) -> Stateful<Div> {
    let selector = text.clone();
    div()
        .id(id)
        .debug_selector(move || selector)
        .role(Role::Label)
        .aria_label(text.clone())
        .child(text)
}

pub fn state_text(state: &SaveState) -> &'static str {
    match state {
        SaveState::Saved => "Saved",
        SaveState::Saving => "Saving…",
        SaveState::OnThisComputerOnly => "Saved on this computer only",
        SaveState::Gone => "The file has disappeared",
        SaveState::NotSaved(_) => "Not saved",
    }
}
