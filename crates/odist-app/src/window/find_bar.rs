use super::commands::WindowCommand;
use super::dialogs::field;
use super::main_window::MainWindow;
use super::search::SearchCommand;
use super::toolbar::{frame, icon};
use crate::commands::bindings_in;
use crate::editor::Covered;
use crate::keys::{CommandHost, Keys};
use crate::theme::{Theme, small_font_size};
use crate::theme::{on_screen, px, row_height, scale};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Result, Role, StatefulInteractiveElement, Styled, Subscription, Toggled, Window,
    div, prelude::FluentBuilder,
};
use gpui_component::input::{Input, InputEvent, InputState};
use odist_commands::{Command, LocalCommand, Place, System};

const CONTEXT: &str = "OdistFind";
const MARGIN: f32 = 14.0;
const TOP: f32 = 8.0;
const PADDING: f32 = 6.0;
const ROW: f32 = 32.0;
const LEAST_WIDTH: f32 = 360.0;
const MOST_WIDTH: f32 = 540.0;
const STATUS_WIDTH: f32 = 80.0;
const ICON: f32 = 16.0;
const REPLACEMENT: &str = "Replace with";

pub fn bind_keys(cx: &mut App) -> Result<()> {
    let bindings = bindings_in(Place::FindBar, CONTEXT, cx)?;
    cx.bind_keys(bindings);
    Ok(())
}

pub struct Fields {
    pattern: Entity<InputState>,
    replacement: Entity<InputState>,
    container: FocusHandle,
    _typing: [Subscription; 2],
}

enum Face {
    Word(&'static str),
    Icon(&'static str),
}

impl MainWindow {
    fn fields(&mut self, window: &mut Window, cx: &mut Context<Self>) -> &Fields {
        self.search.fields.get_or_insert_with(|| {
            let pattern = cx.new(|cx| InputState::new(window, cx).placeholder("Find"));
            let replacement = cx.new(|cx| InputState::new(window, cx).placeholder(REPLACEMENT));
            let typing = [
                cx.subscribe_in(
                    &pattern,
                    window,
                    |main, field, event, window, cx| match event {
                        InputEvent::Change => {
                            let typed = field.read(cx).value();
                            main.set_pattern(&typed, window, cx);
                        }
                        InputEvent::PressEnter { shift, .. } => {
                            main.submit_search(*shift, window, cx);
                        }
                        _ => {}
                    },
                ),
                cx.subscribe_in(&replacement, window, |main, _, event, window, cx| {
                    if matches!(event, InputEvent::PressEnter { .. }) {
                        main.run_search_command(SearchCommand::ReplaceMatch, window, cx);
                    }
                }),
            ];
            Fields {
                pattern,
                replacement,
                container: cx.focus_handle(),
                _typing: typing,
            }
        })
    }

    pub(super) fn name_replacement(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = if self.search.query().options.regular_expression {
            "Replace with ($1 inserts a group)"
        } else {
            REPLACEMENT
        };
        let field = self.fields(window, cx).replacement.clone();
        field.update(cx, |field, cx| field.set_placeholder(name, window, cx));
    }

    pub(super) fn write_pattern(
        &mut self,
        pattern: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let field = self.fields(window, cx).pattern.clone();
        field.update(cx, |field, cx| field.set_value(pattern, window, cx));
    }

    pub(super) fn focus_pattern(
        &mut self,
        pattern: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.write_pattern(pattern, window, cx);
        self.name_replacement(window, cx);
        let field = self.fields(window, cx).pattern.clone();
        field.update(cx, |field, cx| {
            field.select_all(window, cx);
            field.focus(window, cx);
        });
    }

    pub(super) fn replacement(&self, cx: &App) -> String {
        let fields = self.search.fields.as_ref();
        fields.map_or_else(String::new, |fields| {
            fields.replacement.read(cx).value().to_string()
        })
    }

    pub(super) fn is_find_bar_focused(&self, window: &Window, cx: &App) -> bool {
        let fields = self.search.fields.as_ref();
        self.search.is_open()
            && fields.is_some_and(|fields| fields.container.contains_focused(window, cx))
    }

    pub(super) fn height_of_find_bar(&self, cx: &App) -> f32 {
        let is_shown = self.search.is_open() && !self.is_start_shown(cx);
        let rows = if self.search.is_replacing() { 2.0 } else { 1.0 };
        if is_shown {
            on_screen(TOP + PADDING + rows * (row_height(ROW) + PADDING))
        } else {
            0.0
        }
    }

    pub(super) fn find_bar(
        &self,
        width: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let fields = self.search.fields.as_ref()?;
        let view = self.view(cx).filter(|_| self.search.is_open())?;
        if self.is_start_shown(cx) {
            return None;
        }
        let theme = Theme::of(cx);
        let Covered { left, right } = view.read(cx).covered();
        let [left, right] = [left, right].map(|side| side / scale());
        let room = width - left - right - 2.0 * MARGIN;
        let failed = theme.failed;
        let status = self.search_status(cx);
        let status_color = if self.search.has_failed() {
            failed
        } else {
            theme.muted
        };
        let selector = status.clone();
        let search = div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(
                field(
                    &fields.pattern,
                    Input::new(&fields.pattern).aria_label("Find"),
                    window,
                    cx,
                )
                .when(self.search.has_failed(), |field| field.border_color(failed)),
            )
            .child(self.find_button("editor.find.matchCase", &Face::Word("Aa"), cx))
            .child(self.find_button("editor.find.wholeWord", &Face::Word("Word"), cx))
            .child(self.find_button("editor.find.expression", &Face::Word(".*"), cx))
            .child(self.find_button("editor.findPrevious", &Face::Icon("chevronUp"), cx))
            .child(self.find_button("editor.findNext", &Face::Icon("chevronDown"), cx))
            .child(
                div()
                    .id("find-status")
                    .debug_selector(move || format!("find-{selector}"))
                    .role(Role::Status)
                    .aria_label(status.clone())
                    .flex_none()
                    .min_w(px(STATUS_WIDTH))
                    .pl(px(4.0))
                    .text_size(small_font_size())
                    .text_color(status_color)
                    .child(status),
            )
            .child(self.find_button("editor.find.close", &Face::Icon("windowClose"), cx));
        let replace = self.search.is_replacing().then(|| {
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(
                    field(
                        &fields.replacement,
                        Input::new(&fields.replacement).aria_label(REPLACEMENT),
                        window,
                        cx,
                    )
                    .debug_selector(|| "replace-field".into()),
                )
                .child(self.find_button("editor.find.replaceMatch", &Face::Word("Replace"), cx))
                .child(self.find_button("editor.find.replaceAll", &Face::Word("Replace all"), cx))
        });
        let bar = div()
            .id("find-bar")
            .debug_selector(|| "find-bar".into())
            .key_context(CONTEXT)
            .track_focus(&fields.container)
            .role(Role::Search)
            .aria_label("Find")
            .occlude()
            .absolute()
            .top(px(TOP))
            .right(px(right + MARGIN))
            .w(px(room.clamp(LEAST_WIDTH, MOST_WIDTH)))
            .flex()
            .flex_col()
            .gap(px(PADDING))
            .p(px(PADDING))
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popup)
            .child(search)
            .children(replace);
        Some(bar.into_any_element())
    }

    fn find_button(&self, id: &'static str, face: &Face, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::of(cx);
        let command = Command::find(id).or_else(|| LocalCommand::find(id));
        let title = command.map_or(id, |command| command.title);
        let keys = command.map_or_else(String::new, |command| {
            if LocalCommand::find(id).is_some() {
                let shortcuts = command.default_shortcuts_on(System::CURRENT);
                let keys: Vec<String> = shortcuts.iter().map(ToString::to_string).collect();
                keys.join(" ")
            } else {
                cx.global::<Keys>().shown_for(id)
            }
        });
        let known = WindowCommand::called(id);
        let is_switch = matches!(
            known,
            Some(WindowCommand::Search(
                SearchCommand::SwitchMatchCase
                    | SearchCommand::SwitchWholeWord
                    | SearchCommand::SwitchExpression
            ))
        );
        let needs_matches = !is_switch && id != "editor.find.close";
        let is_enabled = !needs_matches || self.search.count() > 0;
        let is_on = command.is_some_and(|command| self.is_on(command, cx));
        let hint = format!("{title}  {keys}").trim_end().to_owned();
        let face = match face {
            Face::Word(word) => div().px(px(8.0)).child(*word).into_any_element(),
            Face::Icon(name) => div()
                .px(px(6.0))
                .child(icon(name, ICON, theme.text))
                .into_any_element(),
        };
        frame(id, title.to_owned(), Some(hint), is_enabled, is_on, cx)
            .when(is_switch, |button| {
                button.aria_toggled(Toggled::from(is_on))
            })
            .child(face)
            .when(is_enabled, |button| {
                button.on_click(cx.listener(move |main, _, window, cx| {
                    if let Some(command) = command.filter(|command| main.can_run(command, cx)) {
                        main.run_command(command, window, cx);
                    }
                }))
            })
            .into_any_element()
    }
}
