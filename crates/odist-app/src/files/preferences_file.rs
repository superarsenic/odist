use super::project::chosen;
use super::{Problem, Project, ProjectEvent};
use crate::keys::{KeyFile, MappingsFile};
use crate::platform::dialogs;
use gpui::{AppContext, Context, Window};
use odist_workspace::PreferencesFile;
use std::path::{Path, PathBuf};

const NAME: &str = "odist-preferences.json";
const NAME_OF_EARLIER: &str = "preferences-before-import.json";
const NOT_EXPORTED: &str = "The preferences were not exported";
const NOT_IMPORTED: &str = "The preferences were not imported";

fn write(mut file: PreferencesFile, folder: &Path, path: &Path) -> Result<(), String> {
    file.keys = KeyFile::in_folder(folder).content()?;
    file.mappings = MappingsFile::in_folder(folder).content()?;
    file.write(path)
        .map_err(|error| format!("{} can't be written: {error}", path.display()))
}

impl Project {
    pub fn export_preferences(&self, window: &mut Window, cx: &mut Context<Self>) {
        let folder = self.documents_folder();
        let choosing = dialogs(cx).choose_new_path(&folder, NAME, cx);
        cx.spawn_in(window, async move |project, cx| {
            let path = chosen(choosing.await, &project, cx)?;
            let writing = project.update(cx, |project, cx| {
                let file = project.settings()?.exported();
                let folder = project.data_folder();
                Some(cx.background_spawn(async move {
                    write(file, &folder, &path)
                        .map(|()| format!("Preferences exported to {}.", path.display()))
                }))
            });
            let written = writing.ok()??.await;
            let told = project.update(cx, |_, cx| tell(written, NOT_EXPORTED, cx));
            told.ok()
        })
        .detach();
    }

    pub fn import_preferences(&self, window: &mut Window, cx: &mut Context<Self>) {
        let choosing = dialogs(cx).choose_file("Import", cx);
        cx.spawn_in(window, async move |project, cx| {
            let path = chosen(choosing.await, &project, cx)?;
            let preparing = project.update(cx, |project, cx| {
                let earlier = project.settings()?.exported();
                let folder = project.data_folder();
                Some(cx.background_spawn(async move { prepare(&path, earlier, &folder) }))
            });
            let prepared = preparing.ok()??.await;
            let used = project.update(cx, |project, cx| {
                let done = prepared.map(|(file, earlier)| {
                    if let Some(settings) = project.settings() {
                        settings.import(&file);
                    }
                    project.read_extensions(cx);
                    cx.emit(ProjectEvent::SettingsChanged);
                    let earlier = earlier.display();
                    format!("Preferences imported. The earlier ones are in {earlier}.")
                });
                tell(done, NOT_IMPORTED, cx);
            });
            used.ok()
        })
        .detach();
    }
}

fn prepare(
    path: &Path,
    earlier: PreferencesFile,
    folder: &Path,
) -> Result<(PreferencesFile, PathBuf), String> {
    let mut file = PreferencesFile::read(path).map_err(|error| error.to_string())?;
    let kept = folder.join(NAME_OF_EARLIER);
    write(earlier, folder, &kept)?;
    if let Some(content) = file.keys.take() {
        KeyFile::in_folder(folder).use_content(content)?;
    }
    if let Some(content) = file.mappings.take() {
        MappingsFile::in_folder(folder).use_content(&content)?;
    }
    Ok((file, kept))
}

fn tell(done: Result<String, String>, title: &str, cx: &mut Context<Project>) {
    cx.emit(match done {
        Ok(text) => ProjectEvent::Message(text.into()),
        Err(reason) => ProjectEvent::Problem(Problem::plain(title, reason)),
    });
}
