use super::button::button;
use super::dialogs::{Dismiss, frame, heading};
use super::main_window::{MainWindow, Question};
use crate::files::{Project, VaultImport, VaultImportEvent};
use crate::theme::{Theme, px, space};
use gpui::{
    App, AppContext, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, Role, StatefulInteractiveElement, Styled, Subscription, Window, div,
    relative,
};
use gpui_component::FocusTrapElement;
use std::path::PathBuf;

const WIDTH: f32 = 420.0;
const BAR_HEIGHT: f32 = 6.0;
const TITLE: &str = "Importing Obsidian vault";

pub struct VaultDialog {
    import: Entity<VaultImport>,
    container: FocusHandle,
    stop: FocusHandle,
    _changes: Subscription,
}

impl VaultDialog {
    fn new(import: Entity<VaultImport>, cx: &mut Context<Self>) -> Self {
        let changes = cx.observe(&import, |_, _, cx| cx.notify());
        Self {
            import,
            container: cx.focus_handle(),
            stop: cx.focus_handle(),
            _changes: changes,
        }
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        self.import.update(cx, VaultImport::stop);
    }
}

impl Focusable for VaultDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.stop.clone()
    }
}

impl Render for VaultDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let import = self.import.read(cx);
        let (status, share) = (import.status(), import.share());
        let stop = button("stop-import", "Stop", &self.stop, cx)
            .on_click(cx.listener(|dialog, _, _, cx| dialog.stop(cx)));
        frame(WIDTH, cx)
            .role(Role::Dialog)
            .aria_label(TITLE)
            .on_action(cx.listener(|dialog, _: &Dismiss, _, cx| dialog.stop(cx)))
            .child(heading(TITLE))
            .child(
                div()
                    .debug_selector(|| "vault-status".into())
                    .text_color(theme.muted)
                    .child(status),
            )
            .child(
                div()
                    .h(px(BAR_HEIGHT))
                    .w_full()
                    .rounded(theme.radius)
                    .bg(theme.pressed)
                    .child(
                        div()
                            .h_full()
                            .w(relative(share))
                            .rounded(theme.radius)
                            .bg(theme.accent),
                    ),
            )
            .child(div().flex().justify_end().gap(space(8.0)).child(stop))
            .focus_trap("vault", &self.container)
    }
}

impl MainWindow {
    pub(super) fn import_vault(
        &mut self,
        vault: PathBuf,
        folder: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.has_dialog() {
            return;
        }
        let project = self.project().clone();
        let computer = project.read(cx).computer().clone();
        let import = cx.new(|cx| VaultImport::new(vault, folder, computer, cx));
        let dialog = cx.new(|cx| VaultDialog::new(import.clone(), cx));
        let answer = cx.subscribe_in(
            &import,
            window,
            move |main, _, event: &VaultImportEvent, window, cx| {
                main.close_dialog(window, cx);
                project.update(cx, |project: &mut Project, cx| {
                    project.take_vault(event, window, cx);
                });
            },
        );
        self.ask(Question::Vault(dialog), answer, window, cx);
    }
}
