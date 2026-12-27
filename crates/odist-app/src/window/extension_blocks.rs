use super::main_window::MainWindow;
use super::palette_entries::{Choice, Entry, Offered, Pick, PickSearch};
use gpui::{App, Context, Window};
use odist_commands::Condition;
use odist_core::edit::BlockType;

impl MainWindow {
    pub(super) fn has_extension_blocks(&self, cx: &App) -> bool {
        let has_place = |view: &gpui::Entity<crate::editor::EditorView>| {
            view.read(cx).page().meets(Condition::CanHoldTable)
        };
        !self.project().read(cx).extension_blocks().is_empty()
            && !self.is_start_shown(cx)
            && self.view(cx).is_some_and(|view| has_place(&view))
    }

    pub(super) fn offer_extension_blocks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let blocks = self.project().read(cx).extension_blocks().iter();
        let entries = blocks.map(|block| {
            let title = block.name.to_string();
            Entry::option(title, Choice::ExtensionBlock(block.clone()), false)
        });
        let pick = Pick {
            search: PickSearch::Letters,
            title: "Block from an extension",
            nothing_found: "No blocks match",
            entries: entries.collect(),
        };
        self.open_palette(Offered::picking(pick), "", window, cx);
    }

    pub(super) fn insert_extension_block(
        &mut self,
        kind: &BlockType,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(view) = self.view(cx) {
            view.update(cx, |view, cx| view.insert_extension_block(kind, window, cx));
        }
    }
}
