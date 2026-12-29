use super::computer::{Computer, Opened, OpeningNotes};
use super::problem::{Problem, in_plain_words};
use super::project::{Project, ProjectEvent};
use crate::platform::dialogs;
use gpui::{AppContext, Context, Window};
use odist_core::StyleSheet;
use odist_interchange::portable_name;
use odist_store::{DocumentStore, StoreError};
use odist_workspace::import_chapter;
use std::fs;
use std::path::{Path, PathBuf};

const NOT_IMPORTED: &str = "Some files were not imported";
const NO_PROJECT: &str = "The project was not created";
const WITHOUT_IMAGES: &str = "Imported without some images";
const ABOUT_IMAGES: &str =
    "These images are missing or can't be shown. Their descriptions are in the text instead.";

#[derive(Default)]
struct Imported {
    count: usize,
    last: Option<(PathBuf, DocumentStore)>,
    refused: Vec<String>,
    incomplete: Vec<String>,
}

impl Imported {
    fn from(files: &[PathBuf], folder: &Path, sheet: &StyleSheet, computer: &Computer) -> Self {
        let mut imported = Self::default();
        for file in files {
            let create =
                |path: &Path, document: &_, assets: &[_]| computer.create(path, document, assets);
            match import_chapter(file, folder, sheet, create) {
                Ok(chapter) => {
                    if !chapter.missing_pictures.is_empty() {
                        let name = file.file_name().unwrap_or(file.as_os_str());
                        let missing = chapter.missing_pictures.join(", ");
                        let line = format!("{}: {missing}", name.to_string_lossy());
                        imported.incomplete.push(line);
                    }
                    imported.keep(chapter.chapter.inside(folder), chapter.store);
                }
                Err(problem) => imported.refused.push(problem.to_string()),
            }
        }
        imported
    }

    fn keep(&mut self, path: PathBuf, store: DocumentStore) {
        self.count += 1;
        if let Some((former, store)) = self.last.replace((path, store))
            && let Err(error) = store.close()
        {
            eprintln!("{} is not finished yet: {error}", former.display());
        }
    }
}

impl Project {
    pub(super) fn free_folder(&self, name: &str) -> PathBuf {
        let projects = self.projects_folder();
        let name = portable_name(name);
        let first = projects.join(&name);
        let numbered = (2..).map(|number| projects.join(format!("{name} {number}")));
        let mut folders = std::iter::once(first.clone()).chain(numbered);
        folders
            .find(|folder| folder.symlink_metadata().is_err())
            .unwrap_or(first)
    }

    pub fn choose_files_for_new_project(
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
        let choosing = dialogs(cx).choose_files("Import", cx);
        cx.spawn_in(window, async move |project, cx| {
            let chosen = choosing.await;
            let _ = project.update_in(cx, |project, window, cx| match chosen {
                Ok(files) => project.import_as_new(named, files, window, cx),
                Err(error) => {
                    let problem = Problem::plain("The files can't be chosen", error);
                    cx.emit(ProjectEvent::Problem(problem));
                }
            });
        })
        .detach();
        Ok(())
    }

    fn import_as_new(
        &mut self,
        named: Option<PathBuf>,
        files: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(first) = files.first() else {
            return;
        };
        let name = first.file_stem().unwrap_or(first.as_os_str());
        let folder = named.unwrap_or_else(|| self.free_folder(&name.to_string_lossy()));
        let computer = self.computer().clone();
        let creating = folder.clone();
        let importing = cx.background_spawn(async move {
            fs::create_dir_all(&creating)?;
            let sheet = StyleSheet::default();
            let mut imported = Imported::from(&files, &creating, &sheet, &computer);
            if let Some((_, store)) = imported.last.take() {
                store.close()?;
            } else {
                let _ = fs::remove_dir(&creating);
            }
            Ok::<_, StoreError>(imported)
        });
        cx.spawn_in(window, async move |project, cx| {
            let imported = importing.await;
            let _ = project.update_in(cx, |project, window, cx| match imported {
                Ok(imported) => {
                    if imported.count > 0 {
                        project.open_folder(folder, window, cx);
                    }
                    project.take_imported(imported, window, cx);
                }
                Err(error) => {
                    let problem = Problem::plain(NO_PROJECT, in_plain_words(&error));
                    cx.emit(ProjectEvent::Problem(problem));
                }
            });
        })
        .detach();
    }

    pub fn choose_chapters_to_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.folder().is_none() {
            return;
        }
        let choosing = dialogs(cx).choose_files("Import", cx);
        cx.spawn_in(window, async move |project, cx| {
            let chosen = choosing.await;
            let _ = project.update_in(cx, |project, window, cx| match chosen {
                Ok(files) => project.import_chapters(files, window, cx),
                Err(error) => {
                    let problem = Problem::plain("The files can't be chosen", error);
                    cx.emit(ProjectEvent::Problem(problem));
                }
            });
        })
        .detach();
    }

    pub fn import_chapters(
        &mut self,
        files: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(folder) = self.folder().map(Path::to_owned) else {
            return;
        };
        if files.is_empty() {
            return;
        }
        let computer = self.computer().clone();
        let sheet = StyleSheet::new(self.styles().clone());
        let importing =
            cx.background_spawn(async move { Imported::from(&files, &folder, &sheet, &computer) });
        cx.spawn_in(window, async move |project, cx| {
            let imported = importing.await;
            let _ = project.update_in(cx, |project, window, cx| {
                project.take_imported(imported, window, cx);
            });
        })
        .detach();
    }

    fn take_imported(&mut self, imported: Imported, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((path, store)) = imported.last {
            let notes = OpeningNotes::default();
            self.add(path, Ok(Opened { store, notes }), window, cx);
        }
        if imported.count > 1 {
            let text = format!("{} chapters were imported", imported.count);
            cx.emit(ProjectEvent::Message(text.into()));
        }
        if !imported.refused.is_empty() {
            let text = imported.refused.join("\n");
            cx.emit(ProjectEvent::Problem(Problem::plain(NOT_IMPORTED, text)));
        }
        if !imported.incomplete.is_empty() {
            let text = format!("{ABOUT_IMAGES}\n\n{}", imported.incomplete.join("\n"));
            cx.emit(ProjectEvent::Problem(Problem::plain(WITHOUT_IMAGES, text)));
        }
    }
}
