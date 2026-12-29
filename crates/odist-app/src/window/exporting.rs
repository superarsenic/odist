use super::export_dialog::{ExportClosed, ExportDialog};
use super::main_window::{MainWindow, Question};
use crate::files::Problem;
use gpui::{App, AppContext, Context, Entity, Window};
use odist_workspace::{ExportPlan, ExportScope};

const NOT_NOW: &str = "Odist can't print now";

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
        let Some(plan) = self.plan_of(scope, cx) else {
            return;
        };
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

    fn plan_of(&self, scope: ExportScope, cx: &App) -> Option<ExportPlan> {
        let project = self.project().read(cx);
        let mut plan = self.export_plan.clone();
        let chapters = project.text_chapters().cloned().collect();
        let current = project.current_place(cx);
        plan.begin(project.folder()?, chapters, current.as_ref(), scope);
        Some(plan)
    }

    pub(super) fn print(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_dialog() {
            return;
        }
        self.accept_typed_settings(window, cx);
        let Some(plan) = self.plan_of(ExportScope::Chapter, cx) else {
            return;
        };
        let project = self.project().clone();
        let begun = project.update(cx, |project, cx| project.print(plan.pdf_plan(), cx));
        if let Err(reason) = begun {
            self.tell_problem(Problem::plain(NOT_NOW, reason), window, cx);
        }
    }

    pub fn export_window(&self) -> Option<&Entity<ExportDialog>> {
        match self.question()? {
            Question::Export(dialog) => Some(dialog),
            _ => None,
        }
    }
}
