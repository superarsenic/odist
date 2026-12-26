use super::main_window::MainWindow;
use super::palette_entries::{Choice, Entry, Offered, Pick};
use crate::editor::{BoxCommand, EditorCommand};
use crate::files::Project;
use crate::keys::CommandHost;
use gpui::{Context, Window};
use scribe_commands::Command;
use scribe_core::style::BoxStyleRef;
use scribe_core::{ColorChoice, NamedColor};

const FURTHER_COMMANDS: [&str; 2] = ["editor.callout.remove", "editor.callout.styles"];

pub fn name_of_box(project: &Project, style: BoxStyleRef) -> String {
    let command = Command::find(&format!("editor.callout.{}", style.name()));
    match command {
        Some(command) => command.title.to_owned(),
        None => project.styles().boxes.name(style).unwrap_or_default(),
    }
}

impl MainWindow {
    pub(super) fn change_box(
        &mut self,
        command: BoxCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(view) = self.view(cx) {
            view.update(cx, |view, cx| {
                view.run_command_of_text(EditorCommand::Box(command), window, cx);
            });
        }
    }

    pub(super) fn offer_box_styles(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.view(cx) else {
            return;
        };
        let page = view.read(cx).page();
        let project = self.project().read(cx);
        let styles = project.styles().boxes.keys().map(|style| {
            let is_current = page.is_on_in_box(BoxCommand::Toggle(style));
            Entry::option(name_of_box(project, style), Choice::Box(style), is_current)
        });
        let further = FURTHER_COMMANDS.into_iter().filter_map(Command::find);
        let further = further
            .filter(|command| self.can_run(command, cx))
            .map(|command| {
                Entry::option(command.title.to_owned(), Choice::Command(command), false)
            });
        let pick = Pick {
            title: "Box styles",
            nothing_found: "No box styles match",
            entries: styles.chain(further).collect(),
        };
        self.open_palette(Offered::picking(pick), "", window, cx);
    }

    pub(super) fn offer_box_colors(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.view(cx) else {
            return;
        };
        let page = view.read(cx).page();
        let option = |title: String, color: Option<ColorChoice>| {
            Entry::option(title, Choice::BoxColor(color), page.has_box_color(color))
        };
        let named = NamedColor::ALL.map(|name| {
            let title = title_of_color(name);
            option(title, Some(ColorChoice::Named(name)))
        });
        let of_the_style = option("As in the style".to_owned(), None);
        let pick = Pick {
            title: "Colour of the box",
            nothing_found: "No colours match",
            entries: std::iter::once(of_the_style).chain(named).collect(),
        };
        self.open_palette(Offered::picking(pick), "", window, cx);
    }
}

fn title_of_color(color: NamedColor) -> String {
    let mut title = color.name().to_owned();
    if let Some(first) = title.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    title
}
