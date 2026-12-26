use super::main_window::MainWindow;
use crate::files::{Problem, Project};
use crate::keys::{KeyFile, NewKeys, TIME_BETWEEN_LOOKS};
use gpui::{AppContext, Context, Entity, Task, Window};

const TITLE: &str = "Key bindings";

impl MainWindow {
    pub(super) fn watch_keys(
        project: &Entity<Project>,
        window: &Window,
        cx: &Context<Self>,
    ) -> Task<()> {
        let mut file = KeyFile::in_folder(&project.read(cx).data_folder());
        cx.spawn_in(window, async move |main, cx| {
            loop {
                let looking = cx.background_spawn(async move {
                    let found = file.look();
                    (file, found)
                });
                let found;
                (file, found) = looking.await;
                if let Some(found) = found {
                    let used = main.update_in(cx, |main, window, cx| {
                        main.use_keys(found, window, cx);
                    });
                    if used.is_err() {
                        return;
                    }
                }
                cx.background_executor().timer(TIME_BETWEEN_LOOKS).await;
            }
        })
    }

    fn use_keys(&mut self, mut found: NewKeys, window: &mut Window, cx: &mut Context<Self>) {
        if found.use_in(cx) {
            self.use_leader(cx);
            cx.notify();
        }
        if let Some(complaint) = found.complaint {
            self.tell_problem(Problem::plain(TITLE, complaint), window, cx);
        }
    }

    pub(super) fn edit_keys(&self, window: &Window, cx: &Context<Self>) {
        let file = KeyFile::in_folder(&self.project().read(cx).data_folder());
        let preparing = cx.background_spawn(async move { file.prepare_to_edit() });
        cx.spawn_in(window, async move |main, cx| {
            let prepared: Result<std::path::PathBuf, String> = preparing.await;
            let _ = main.update_in(cx, |main, window, cx| match prepared {
                Ok(path) => cx.open_with_system(&path),
                Err(reason) => main.tell_problem(Problem::plain(TITLE, reason), window, cx),
            });
        })
        .detach();
    }
}
