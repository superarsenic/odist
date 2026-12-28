use super::extension_blocks::{INSERT_BLOCK, block_called, command_of_block};
use super::main_window::MainWindow;
use super::style_key::{StyleKey, StyleTab};
use super::toolbar::command_of;
use crate::editor::{BoxCommand, EditorCommand};
use crate::files::Project;
use crate::keys::{CommandHost, Keys, OwnCommand};
use gpui::{App, Context, Window};
use odist_commands::{Category, Command, Condition};
use odist_core::style::BoxStyleRef;
use odist_core::{CharacterStyleRef, Id, StyleRef};

const fn prefix_of(tab: StyleTab) -> &'static str {
    match tab {
        StyleTab::Paragraph => "editor.style.apply.",
        StyleTab::Character => "editor.character.apply.",
        StyleTab::Box => "editor.callout.apply.",
    }
}

const fn category_of(tab: StyleTab) -> Category {
    match tab {
        StyleTab::Paragraph => Category::Style,
        StyleTab::Character => Category::CharacterStyle,
        StyleTab::Box => Category::Box,
    }
}

fn own_style_called(command: &str) -> Option<StyleKey> {
    StyleTab::ALL.into_iter().find_map(|tab| {
        let id = Id::parse(command.strip_prefix(prefix_of(tab))?)?;
        Some(tab.own(id))
    })
}

fn own_commands(project: &Project) -> Vec<OwnCommand> {
    let styles = project.styles();
    let keys = StyleTab::ALL.into_iter().flat_map(|tab| tab.keys(styles));
    let own = keys.filter(|style| style.is_own());
    let styles = own.map(|style| OwnCommand {
        id: style.command(),
        title: style.title(project),
        category: category_of(style.tab()),
    });
    let blocks = project.block_types().into_iter().map(|block| OwnCommand {
        id: command_of_block(&block),
        title: block.name.to_string(),
        category: Category::Insert,
    });
    styles.chain(blocks).collect()
}

impl StyleKey {
    pub const fn is_applied_by_hand(self) -> bool {
        !matches!(self, Self::Paragraph(style) if style.is_of_contents())
    }

    pub fn command(self) -> String {
        let prefix = prefix_of(self.tab());
        match self {
            Self::Paragraph(StyleRef::Custom(id))
            | Self::Character(CharacterStyleRef::Custom(id))
            | Self::Box(BoxStyleRef::Custom(id)) => format!("{prefix}{id}"),
            Self::Paragraph(style) => {
                command_of(style).map_or_else(String::new, |known| known.id.to_owned())
            }
            Self::Character(style) => format!("{prefix}{}", style.name().to_lowercase()),
            Self::Box(style) => format!("editor.callout.{}", style.name()),
        }
    }

    const fn applied(self) -> (EditorCommand, Condition) {
        match self {
            Self::Paragraph(style) => (EditorCommand::ApplyStyle(style), Condition::HasStyle),
            Self::Character(style) => (
                EditorCommand::CharacterStyle(Some(style)),
                Condition::HasStyle,
            ),
            Self::Box(style) => (
                EditorCommand::Box(BoxCommand::Toggle(style)),
                Condition::HasBoxStyle,
            ),
        }
    }
}

impl MainWindow {
    pub(super) fn follow_own_styles(&self, cx: &mut Context<Self>) {
        let mut own = own_commands(self.project().read(cx));
        own.extend(self.extension_commands(cx));
        if cx.global::<Keys>().own_commands() != own {
            cx.global_mut::<Keys>().use_own_commands(own);
        }
    }

    pub(super) fn can_run_own(&self, id: &str, cx: &App) -> bool {
        if self.extension_command(id, cx).is_some() {
            return true;
        }
        let view = self.view(cx).filter(|_| !self.is_start_shown(cx));
        if block_called(id, self.project().read(cx)).is_some() {
            return Command::find(INSERT_BLOCK).is_some_and(|command| self.can_run(command, cx));
        }
        let style = own_style_called(id);
        let style = style.filter(|style| style.is_in(self.project().read(cx).styles()));
        view.zip(style).is_some_and(|(view, style)| {
            let (command, needs) = style.applied();
            view.read(cx).page().can_run(command, needs)
        })
    }

    pub(super) fn run_own(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.can_run_own(id, cx) {
            return false;
        }
        if let Some(command) = self.extension_command(id, cx) {
            self.run_extension(&command, window, cx);
            return true;
        }
        if let Some(block) = block_called(id, self.project().read(cx)) {
            self.put_extension_block(&block, window, cx);
            return true;
        }
        let Some((view, style)) = self.view(cx).zip(own_style_called(id)) else {
            return false;
        };
        view.update(cx, |view, cx| {
            view.run_command_of_text(style.applied().0, window, cx);
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use odist_commands::belongs_to_project;
    use odist_core::style::Styles;

    #[test]
    fn every_built_in_style_has_a_known_command() {
        for tab in StyleTab::ALL {
            for style in tab.keys(&Styles::default()) {
                let command = style.command();
                if !style.is_applied_by_hand() {
                    assert_eq!(command, "");
                    continue;
                }
                assert!(Command::find(&command).is_some(), "{style:?}: {command}");
                assert_eq!(own_style_called(&command), None);
            }
        }
    }

    #[test]
    fn the_command_of_an_own_style_leads_back_to_it() {
        for tab in StyleTab::ALL {
            let style = tab.own(Id::generate());
            assert!(belongs_to_project(&style.command()));
            assert_eq!(own_style_called(&style.command()), Some(style));
        }
    }
}
