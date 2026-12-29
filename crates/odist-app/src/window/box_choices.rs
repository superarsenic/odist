use super::color_chooser::{Swatch, own_swatches};
use super::main_window::MainWindow;
use super::palette_entries::{Choice, Entry, Offered, Pick, PickSearch};
use super::toolbar::{color_on_page, shading_swatches, shown_color, swatches_for};
use crate::editor::{BoxCommand, EditorCommand, palette};
use crate::files::Project;
use crate::keys::CommandHost;
use crate::theme::Theme;
use gpui::{App, Context, Hsla, Window};
use odist_commands::{Command, Contents};
use odist_core::style::{BoxChanges, BoxLook, BoxStyleRef};
use odist_core::{ColorChoice, NamedColor};

const FURTHER_COMMANDS: [&str; 2] = ["editor.callout.remove", "editor.callout.styles"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoxColor {
    Background,
    Edge,
    Label,
    Text,
    OfOneBox,
}

impl BoxColor {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Background => "Background",
            Self::Edge => "Line colour",
            Self::Label => "Label colour",
            Self::Text => "Text colour",
            Self::OfOneBox => "Own colour",
        }
    }

    pub const fn without(self) -> &'static str {
        match self {
            Self::Background => "No background",
            Self::Edge | Self::Label => "As the text",
            Self::Text => "Automatic",
            Self::OfOneBox => "As in the box style",
        }
    }

    pub const fn of(self, look: &BoxLook) -> Option<ColorChoice> {
        match self {
            Self::Background => look.background,
            Self::Edge => look.edge_color,
            Self::Label => look.label_color,
            Self::Text => look.text_color,
            Self::OfOneBox => None,
        }
    }

    pub const fn is_changed(self, own: &BoxChanges) -> bool {
        match self {
            Self::Background => own.background.is_some(),
            Self::Edge => own.edge_color.is_some(),
            Self::Label => own.label_color.is_some(),
            Self::Text => own.text_color.is_some(),
            Self::OfOneBox => false,
        }
    }

    pub fn set(self, own: &mut BoxChanges, color: Option<ColorChoice>) {
        match self {
            Self::Background => own.background = Some(color),
            Self::Edge => own.edge_color = Some(color),
            Self::Label => own.label_color = Some(color),
            Self::Text => own.text_color = Some(color),
            Self::OfOneBox => {}
        }
    }

    pub fn on_page(self, choice: ColorChoice, has_pages: bool, cx: &App) -> Hsla {
        let palette = palette(&Theme::of(cx), has_pages);
        match self {
            Self::Background => shown_color(palette.box_background(choice)),
            Self::Edge | Self::OfOneBox => shown_color(palette.box_edge(Some(choice))),
            Self::Label | Self::Text => color_on_page(Contents::TextColors, choice, has_pages, cx),
        }
    }
}

pub fn box_color_swatches(color: BoxColor, has_pages: bool, cx: &App) -> Vec<Swatch> {
    let swatches = match color {
        BoxColor::Background => shading_swatches(has_pages, cx),
        BoxColor::Edge | BoxColor::OfOneBox | BoxColor::Label | BoxColor::Text => {
            swatches_for(Contents::TextColors, has_pages, cx).1
        }
    };
    let on_page = |swatch: Swatch| match swatch.choice {
        Some(choice) => Swatch {
            shown: Some(color.on_page(choice, has_pages, cx)),
            ..swatch
        },
        None => Swatch {
            label: color.without().to_owned(),
            ..swatch
        },
    };
    swatches.into_iter().map(on_page).collect()
}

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
            search: PickSearch::Letters,
            title: "Box styles".into(),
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
        let own = own_swatches(cx).into_iter();
        let own = own.map(|swatch| option(swatch.label, swatch.choice));
        let of_the_style = option("As in the style".to_owned(), None);
        let pick = Pick {
            search: PickSearch::Letters,
            title: "Colour of the box".into(),
            nothing_found: "No colours match",
            entries: std::iter::once(of_the_style)
                .chain(named)
                .chain(own)
                .collect(),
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
