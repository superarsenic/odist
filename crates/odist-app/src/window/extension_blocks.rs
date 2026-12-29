use super::main_window::MainWindow;
use super::palette_entries::{Choice, Entry, Offered, Pick, PickSearch};
use crate::files::Project;
use crate::keys::CommandHost;
use gpui::{App, Context, Focusable, Window};
use odist_commands::Command;
use odist_core::style::BlockType;
use odist_workspace::Switch;

pub const INSERT_BLOCK: &str = "editor.extensionBlock.insert";
const FURTHER_COMMANDS: [&str; 2] = [
    "editor.extensionBlock.remove",
    "editor.extensionBlock.styles",
];
const PUT_BLOCK: &str = "editor.extensionBlock.apply.";

pub fn command_of_block(block: &BlockType) -> String {
    format!("{PUT_BLOCK}{}", block.id)
}

pub fn block_called(command: &str, project: &Project) -> Option<BlockType> {
    let id = command.strip_prefix(PUT_BLOCK)?;
    let mut blocks = project.block_types().into_iter();
    blocks.find(|block| *block.id == *id)
}

impl MainWindow {
    pub(super) fn offers_ttrpg(&self, cx: &App) -> bool {
        self.is_shown(Switch::TtrpgExtension, cx) && self.view(cx).is_some()
    }

    pub(super) fn has_extension_blocks(&self, cx: &App) -> bool {
        let project = self.project().read(cx);
        let has_blocks = !project.extension_blocks().is_empty()
            || project.styles().blocks.iter().next().is_some();
        has_blocks && project.current().is_some() && !self.is_start_shown(cx)
    }

    pub(super) fn offer_extension_blocks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self
            .view(cx)
            .and_then(|view| view.read(cx).page().block_type());
        let blocks = self.project().read(cx).block_types().into_iter();
        let entries = blocks.map(|block| {
            let is_current = current.as_ref() == Some(&block.id);
            Entry::option(
                block.name.to_string(),
                Choice::ExtensionBlock(block),
                is_current,
            )
        });
        let further = FURTHER_COMMANDS.into_iter().filter_map(Command::find);
        let further = further
            .filter(|command| self.can_run(command, cx))
            .map(|command| {
                Entry::option(command.title.to_owned(), Choice::Command(command), false)
            });
        let title = match &current {
            Some(_) => "Style of the block",
            None => "Block",
        };
        let pick = Pick {
            search: PickSearch::Letters,
            title: title.into(),
            nothing_found: "No blocks match",
            entries: entries.chain(further).collect(),
        };
        self.open_palette(Offered::picking(pick), "", window, cx);
    }

    pub(super) fn put_extension_block(
        &mut self,
        kind: &BlockType,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(view) = self.view(cx) {
            view.update(cx, |view, cx| view.put_extension_block(kind, window, cx));
            window.focus(&view.focus_handle(cx), cx);
        }
    }
}
