use super::project::Project;
use gpui::{AnyWindowHandle, App, AppContext, Entity, EntityId, Global, WeakEntity};
use std::path::{Path, PathBuf};

struct Shown {
    window: AnyWindowHandle,
    project: WeakEntity<Project>,
}

#[derive(Default)]
pub struct OpenProjects(Vec<Shown>);

impl Global for OpenProjects {}

fn known_as(folder: &Path) -> PathBuf {
    folder.canonicalize().unwrap_or_else(|_| {
        let whole = std::path::absolute(folder);
        whole.unwrap_or_else(|_| folder.to_owned())
    })
}

pub fn is_same_folder(one: &Path, other: &Path) -> bool {
    one == other || known_as(one) == known_as(other)
}

impl OpenProjects {
    pub fn begin(cx: &mut App) {
        cx.set_global(Self::default());
    }

    pub fn has_begun(cx: &App) -> bool {
        cx.has_global::<Self>()
    }

    pub fn add(window: AnyWindowHandle, project: WeakEntity<Project>, cx: &mut App) {
        if Self::has_begun(cx) {
            let known = &mut cx.global_mut::<Self>().0;
            known.retain(|shown| shown.project.upgrade().is_some());
            known.push(Shown { window, project });
        }
    }

    pub fn others(than: EntityId, cx: &App) -> Vec<(AnyWindowHandle, Entity<Project>)> {
        let shown = cx.try_global::<Self>().map_or(&[][..], |known| &known.0);
        let open = cx.windows();
        let shown = shown.iter().filter(|shown| open.contains(&shown.window));
        let projects = shown.filter_map(|shown| Some((shown.window, shown.project.upgrade()?)));
        projects
            .filter(|(_, project)| project.entity_id() != than)
            .collect()
    }

    pub fn showing(
        folder: &Path,
        than: EntityId,
        cx: &App,
    ) -> Option<(AnyWindowHandle, Entity<Project>)> {
        let mut others = Self::others(than, cx).into_iter();
        others.find(|(_, project)| {
            let shown = project.read(cx).folder_shown_or_awaited();
            shown.is_some_and(|shown| is_same_folder(shown, folder))
        })
    }

    pub fn finish_others(than: EntityId, cx: &mut App) {
        for (window, project) in Self::others(than, cx) {
            let _ = cx.update_window(window, |_, window, cx| {
                project.update(cx, |project, cx| project.finish(window, cx));
            });
        }
    }
}
