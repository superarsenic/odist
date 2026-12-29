use super::computer::Computer;
use super::mailbox::mailbox;
use super::problem::{Problem, in_plain_words};
use super::project::{Project, ProjectEvent};
use crate::platform::dialogs;
use gpui::{AppContext, Context, EventEmitter, SharedString, Task, Window};
use odist_workspace::{Cancel, ImportedVault, VaultProblem, VaultStep, import_vault};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const NOT_IMPORTED: &str = "The vault was not imported";
const STOPPING: &str = "Stopping…";

pub struct VaultImportEvent {
    folder: PathBuf,
    result: Result<ImportedVault, VaultProblem>,
}

pub struct VaultImport {
    status: SharedString,
    share: f32,
    cancel: Cancel,
    _work: Task<()>,
}

impl EventEmitter<VaultImportEvent> for VaultImport {}

impl Drop for VaultImport {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

impl VaultImport {
    pub fn new(
        vault: PathBuf,
        folder: PathBuf,
        computer: Arc<Computer>,
        cx: &mut Context<Self>,
    ) -> Self {
        let cancel = Cancel::default();
        let is_cancelled = cancel.clone();
        let (sender, mut steps) = mailbox();
        let work = cx.spawn(async move |import, cx| {
            let project = folder.clone();
            let writing = cx.background_spawn(async move {
                let create = |path: &Path, document: &_, assets: &[_]| {
                    computer.create(path, document, assets)
                };
                import_vault(&vault, &project, create, &is_cancelled, &|step| {
                    sender.send(step);
                })
            });
            while let Some(step) = steps.next().await {
                let _ = import.update(cx, |import: &mut Self, cx| import.show(step, cx));
            }
            let result = writing.await;
            let _ = import.update(cx, |_, cx| {
                cx.emit(VaultImportEvent { folder, result });
            });
        });
        Self {
            status: "Looking for notes…".into(),
            share: 0.0,
            cancel,
            _work: work,
        }
    }

    pub fn status(&self) -> SharedString {
        self.status.clone()
    }

    pub fn share(&self) -> f32 {
        self.share
    }

    pub fn stop(&mut self, cx: &mut Context<Self>) {
        self.cancel.cancel();
        self.status = STOPPING.into();
        cx.notify();
    }

    fn show(&mut self, step: VaultStep, cx: &mut Context<Self>) {
        if self.cancel.is_cancelled() {
            return;
        }
        let (name, done, total, before) = match step {
            VaultStep::Reading { done, total } => ("Reading note", done, total, 0.0),
            VaultStep::Writing { done, total } => ("Writing chapter", done, total, 0.5),
        };
        self.status = format!("{name} {} of {total}", done + 1).into();
        self.share = before + 0.5 * done as f32 / total.max(1) as f32;
        cx.notify();
    }
}

impl Project {
    pub fn choose_vault(
        &mut self,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let named = if name.trim().is_empty() {
            None
        } else {
            Some(self.folder_for_new(name)?)
        };
        let choosing = dialogs(cx).choose_folder("Import", cx);
        cx.spawn_in(window, async move |project, cx| {
            let chosen = choosing.await;
            let _ = project.update(cx, |project, cx| match chosen {
                Ok(Some(vault)) => {
                    let name = vault.file_name().unwrap_or(vault.as_os_str());
                    let name = name.to_string_lossy();
                    let folder = named.unwrap_or_else(|| project.free_folder(&name));
                    cx.emit(ProjectEvent::VaultChosen { vault, folder });
                }
                Ok(None) => {}
                Err(error) => {
                    let problem = Problem::plain("The folder can't be chosen", error);
                    cx.emit(ProjectEvent::Problem(problem));
                }
            });
        })
        .detach();
        Ok(())
    }

    pub fn take_vault(
        &mut self,
        event: &VaultImportEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match &event.result {
            Ok(imported) => {
                let report = imported.report.clone();
                self.open_in_a_window(event.folder.clone(), report, window, cx);
                let text = format!("Chapters imported: {}", imported.chapters);
                cx.emit(ProjectEvent::Message(text.into()));
            }
            Err(VaultProblem::Stopped) => {}
            Err(problem) => {
                let text = match problem {
                    VaultProblem::NotSaved { name, error } => {
                        format!("“{name}”: {}", in_plain_words(error))
                    }
                    problem => in_a_sentence(&problem.to_string()),
                };
                cx.emit(ProjectEvent::Problem(Problem::plain(NOT_IMPORTED, text)));
            }
        }
    }
}

fn in_a_sentence(problem: &str) -> String {
    let mut letters = problem.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    let sentence: String = first.chain(letters).collect();
    format!("{sentence}.")
}
