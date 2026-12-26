use super::commands::WindowCommand;
use super::main_window::MainWindow;
use super::vim::VimStatus;
use super::word_count::CountText;
use crate::editor::Zoom;
use crate::files::{Chapter, SaveState};
use crate::keys::Keys;
use crate::theme::{RADIUS, SMALL_FONT_SIZE, Theme};
use gpui::{
    AnyElement, App, ClickEvent, Context, Div, Entity, FontWeight, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Role, SharedString, Stateful, StatefulInteractiveElement, Styled,
    div, px, svg,
};
use gpui_component::tooltip::Tooltip;
use scribe_commands::Command;
use scribe_workspace::{LARGEST_ZOOM, SMALLEST_ZOOM, language_name};

const HEIGHT: f32 = 28.0;
const CONTROL_SIZE: f32 = 22.0;
const PERCENTAGE_WIDTH: f32 = 38.0;
const ICON_SIZE: f32 = 14.0;
const DISABLED_OPACITY: f32 = 0.4;

pub fn status_bar(
    chapter: &Entity<Chapter>,
    words: Option<CountText>,
    vim: Option<VimStatus>,
    language: Option<String>,
    exporting: Option<SharedString>,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement + use<> {
    let theme = Theme::of(cx);
    let has_pages = chapter.read(cx).view().read(cx).page().paper().is_some();
    let state = state_text(&chapter.read(cx).state());
    div()
        .id("status-bar")
        .role(Role::Group)
        .aria_label("Status")
        .h(px(HEIGHT))
        .flex_none()
        .px(px(12.0))
        .flex()
        .items_center()
        .gap(px(12.0))
        .border_t_1()
        .border_color(theme.border)
        .bg(theme.surface)
        .text_size(SMALL_FONT_SIZE)
        .text_color(theme.muted)
        .child(
            side()
                .flex()
                .items_center()
                .gap(px(10.0))
                .children(vim.into_iter().flat_map(|vim| vim_part(vim, cx)))
                .children(words.map(counts)),
        )
        .child(zoom_controls(has_pages, cx))
        .child(
            side()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(10.0))
                .children(exporting.map(|status| label("export-status", status.to_string())))
                .children(language.map(|tag| language_button(&tag, cx)))
                .child(label("save-state", state.to_owned())),
        )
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
        .rounded(RADIUS)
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

fn zoom_controls(has_pages: bool, cx: &mut Context<MainWindow>) -> impl IntoElement + use<> {
    let zoom = Zoom::of(cx).0;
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
    let fit = has_pages.then(|| {
        control(
            "view.zoomFitWidth",
            WindowCommand::FitWidth,
            true,
            icon("icons/fit-width.svg", cx),
            cx,
        )
    });
    div()
        .flex()
        .flex_none()
        .items_center()
        .children(steps)
        .children(fit)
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
        WindowCommand::ShowLanguages,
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
    let theme = Theme::of(cx);
    let title = Command::find(id).map_or(id, |command| command.title);
    let keys = cx.global::<Keys>().shown_for(id);
    let described = format!("{title}  {keys}").trim_end().to_owned();
    let button = div()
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
        .rounded(RADIUS)
        .child(content)
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default());
    if !is_enabled {
        return button.opacity(DISABLED_OPACITY).into_any_element();
    }
    button
        .hover(|style| style.bg(theme.hover))
        .active(|style| style.bg(theme.pressed))
        .tooltip(move |window, cx| Tooltip::new(described.clone()).build(window, cx))
        .on_click(cx.listener(move |main, _: &ClickEvent, window, cx| {
            main.run_in_window(command, window, cx);
        }))
        .into_any_element()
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
