use super::main_window::{MainWindow, Question};
use super::revisions_dialog::{RevisionsClosed, RevisionsDialog};
use gpui::{App, AppContext, Context, Focusable, Window};
use odist_core::Id;
use odist_core::edit::{has_revisions, revised_part_at, revised_parts};
use odist_workspace::Switch;

impl MainWindow {
    pub(super) fn offers_review(&self, cx: &App) -> bool {
        self.is_shown(Switch::ReviewExtension, cx) && self.view(cx).is_some()
    }

    pub(super) fn offers_revisions(&self, cx: &App) -> bool {
        self.is_shown(Switch::RevisionsExtension, cx) && self.view(cx).is_some()
    }

    pub(super) fn has_revisions(&self, cx: &App) -> bool {
        let view = self.view(cx).filter(|_| self.offers_revisions(cx));
        view.is_some_and(|view| has_revisions(view.read(cx).page().document()))
    }

    pub(super) fn create_revision(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = self.view(cx) {
            view.update(cx, |view, cx| view.create_revision(window, cx));
            window.focus(&view.focus_handle(cx), cx);
        }
    }

    pub(super) fn show_revisions_at_caret(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.view(cx) else {
            return;
        };
        let page = view.read(cx).page();
        let (document, selection) = (page.document(), page.selection());
        let after_caret = |id: &Id| {
            let parts = revised_parts(document);
            let part = parts.iter().find(|part| part.id == *id);
            let start = part.and_then(|part| part.place.range(document));
            start.is_some_and(|(start, _)| {
                let order = document.compare_positions(selection.caret, start);
                order.is_some_and(std::cmp::Ordering::is_le)
            })
        };
        let parts: Vec<Id> = revised_parts(document).iter().map(|part| part.id).collect();
        let part = revised_part_at(document, selection)
            .map(|part| part.id)
            .or_else(|| parts.iter().copied().find(after_caret))
            .or_else(|| parts.last().copied());
        if let Some(part) = part {
            self.show_revisions(part, window, cx);
        }
    }

    pub(super) fn show_revisions(&mut self, part: Id, window: &mut Window, cx: &mut Context<Self>) {
        let project = self.project().read(cx);
        let (Some(chapter), Some(view)) = (project.current().cloned(), self.view(cx)) else {
            return;
        };
        let fonts = project.fonts().clone();
        let dialog = cx.new(|cx| RevisionsDialog::new(chapter, view, part, fonts, window, cx));
        let closed = cx.subscribe_in(
            &dialog,
            window,
            |main, _, _: &RevisionsClosed, window, cx| {
                main.close_dialog(window, cx);
            },
        );
        self.ask(Question::Revisions(dialog), closed, window, cx);
    }
}
