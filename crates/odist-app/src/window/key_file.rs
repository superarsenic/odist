use super::main_window::MainWindow;
use crate::files::{Problem, Project};
use crate::keys::{KeyFile, MappingsFile, NewKeys, NewMappings, TIME_BETWEEN_LOOKS};
use gpui::{AppContext, Context, Entity, Task, Window};
use std::path::PathBuf;

const TITLE: &str = "Key bindings";
const TITLE_OF_MAPPINGS: &str = "Vim mappings";

impl MainWindow {
    pub(super) fn watch_keys(
        project: &Entity<Project>,
        window: &Window,
        cx: &Context<Self>,
    ) -> Task<()> {
        let folder = project.read(cx).data_folder();
        let mut files = (
            KeyFile::in_folder(&folder),
            MappingsFile::in_folder(&folder),
        );
        cx.spawn_in(window, async move |main, cx| {
            loop {
                let looking = cx.background_spawn(async move {
                    let found = (files.0.look(), files.1.look());
                    (files, found)
                });
                let found;
                (files, found) = looking.await;
                if found != (None, None) {
                    let used = main.update_in(cx, |main, window, cx| {
                        if let Some(keys) = found.0 {
                            main.use_keys(keys, window, cx);
                        }
                        if let Some(mappings) = found.1 {
                            main.use_mappings(mappings, window, cx);
                        }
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

    fn use_mappings(
        &mut self,
        mut found: NewMappings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if found.use_in(cx) {
            self.use_leader(cx);
            cx.notify();
        }
        if let Some(complaint) = found.complaint {
            self.tell_problem(Problem::plain(TITLE_OF_MAPPINGS, complaint), window, cx);
        }
    }

    pub(super) fn edit_mappings(&self, window: &Window, cx: &Context<Self>) {
        let file = MappingsFile::in_folder(&self.project().read(cx).data_folder());
        let preparing = cx.background_spawn(async move { file.prepare_to_edit() });
        Self::open_prepared(TITLE_OF_MAPPINGS, preparing, window, cx);
    }

    pub(super) fn edit_keys(&self, window: &Window, cx: &Context<Self>) {
        let file = KeyFile::in_folder(&self.project().read(cx).data_folder());
        let preparing = cx.background_spawn(async move { file.prepare_to_edit() });
        Self::open_prepared(TITLE, preparing, window, cx);
    }

    fn open_prepared(
        title: &'static str,
        preparing: Task<Result<PathBuf, String>>,
        window: &Window,
        cx: &Context<Self>,
    ) {
        cx.spawn_in(window, async move |main, cx| {
            let prepared = preparing.await;
            let _ = main.update_in(cx, |main, window, cx| match prepared {
                Ok(path) => cx.open_with_system(&path),
                Err(reason) => main.tell_problem(Problem::plain(title, reason), window, cx),
            });
        })
        .detach();
    }
}
