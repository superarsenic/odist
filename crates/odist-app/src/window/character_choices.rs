use super::main_window::MainWindow;
use super::palette_entries::{Choice, Entry, Offered, Pick, PickSearch};
use super::toolbar::color_on_page;
use crate::editor::{EditorCommand, Shared};
use crate::files::Project;
use crate::keys::CommandHost;
use gpui::{
    AnyElement, App, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window,
    div, prelude::FluentBuilder,
};
use odist_commands::{Command, Contents};
use odist_core::style::CharacterLook;
use odist_core::{CharacterStyleRef, Look};
use std::sync::Arc;

const NO_STYLE: &str = "editor.character.none";

pub fn name_of_character_style(project: &Project, style: CharacterStyleRef) -> String {
    let id = style.name().to_lowercase();
    match Command::find(&format!("editor.character.apply.{id}")) {
        Some(command) => command.title.to_owned(),
        None => project.styles().characters.name(style).unwrap_or_default(),
    }
}

pub fn words_in_their_look(
    look: &CharacterLook,
    has_pages: bool,
    name: SharedString,
    cx: &App,
) -> AnyElement {
    let on_page = |contents, choice| color_on_page(contents, choice, has_pages, cx);
    let has = |wanted: Look| look.look.contains(wanted);
    let is_upper_case = has(Look::ALL_CAPS) || has(Look::SMALL_CAPS);
    let words = div()
        .truncate()
        .when_some(look.font.clone(), |words, font: Arc<str>| {
            words.font_family(font)
        })
        .when(has(Look::BOLD), |words| words.font_weight(FontWeight::BOLD))
        .when(has(Look::ITALIC), Styled::italic)
        .when(has(Look::UNDERLINE), Styled::underline)
        .when(has(Look::STRIKETHROUGH), Styled::line_through)
        .when_some(look.color, |words, color| {
            words.text_color(on_page(Contents::TextColors, color))
        })
        .when_some(look.highlight, |words, color| {
            words.bg(on_page(Contents::Highlights, color))
        })
        .child(if is_upper_case {
            name.to_uppercase().into()
        } else {
            name
        });
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .child(words)
        .into_any_element()
}

impl MainWindow {
    pub(super) fn offer_character_styles(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.view(cx) else {
            return;
        };
        let current = view.read(cx).page().character_style();
        let project = self.project().read(cx);
        let styles = project.styles().characters.keys().map(|style| {
            let is_current = current == Shared::Every(style);
            let name = name_of_character_style(project, style);
            Entry::option(name, Choice::CharacterStyle(style), is_current)
        });
        let none = Command::find(NO_STYLE).filter(|command| self.can_run(command, cx));
        let none = none.map(|command| {
            Entry::option(command.title.to_owned(), Choice::Command(command), false)
        });
        let pick = Pick {
            search: PickSearch::Letters,
            title: "Character styles".into(),
            nothing_found: "No character styles match",
            entries: styles.chain(none).collect(),
        };
        self.open_palette(Offered::picking(pick), "", window, cx);
    }

    pub(super) fn switch_character_style(
        &mut self,
        style: CharacterStyleRef,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(view) = self.view(cx) {
            view.update(cx, |view, cx| {
                let command = EditorCommand::CharacterStyle(Some(style));
                view.run_command_of_text(command, window, cx);
            });
        }
    }
}
