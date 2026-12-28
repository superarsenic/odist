use super::export_dialog::{ExportClosed, ExportDialog};
use super::main_window::{MainWindow, Question};
use gpui::{AppContext, Context, Entity, Window};
use odist_workspace::ExportScope;

impl MainWindow {
    pub(super) fn show_export(
        &mut self,
        scope: ExportScope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.has_dialog() {
            return;
        }
        self.accept_typed_settings(window, cx);
        let project = self.project().read(cx);
        let Some(folder) = project.folder() else {
            return;
        };
        let mut plan = self.export_plan.clone();
        let chapters = project.text_chapters().cloned().collect();
        let current = project.current_place(cx);
        plan.begin(folder, chapters, current.as_ref(), scope);
        let project = self.project().clone();
        let dialog = cx.new(|cx| ExportDialog::new(project, plan, cx));
        let answer = cx.subscribe_in(
            &dialog,
            window,
            |main, dialog, _: &ExportClosed, window, cx| {
                main.export_plan = dialog.read(cx).plan().clone();
                main.close_dialog(window, cx);
            },
        );
        self.ask(Question::Export(dialog), answer, window, cx);
    }

    pub fn export_window(&self) -> Option<&Entity<ExportDialog>> {
        match self.question()? {
            Question::Export(dialog) => Some(dialog),
            _ => None,
        }
    }
}
