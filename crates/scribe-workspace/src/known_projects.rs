use crate::{ComputerSettings, Panes, ProjectPath};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) const RECENT: &str = "recentProject/";
pub(crate) const VIEW: &str = "projectView/";

const MOST_SHOWN: usize = 12;
const MOST_REMEMBERED: usize = 100;
const FORMER_CHAPTER: &str = "state.currentChapter";
const FORMER_SPLITS: &str = "state.splits";

fn name_of(project: &Path) -> Option<String> {
    let project: PathBuf = std::path::absolute(project).ok()?.components().collect();
    project.to_str().map(str::to_owned)
}

fn milliseconds_now() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0, |now| u64::try_from(now.as_millis()).unwrap_or(u64::MAX))
}

fn chapter_in(project: &Path) -> impl FnMut(ProjectPath) -> Option<ProjectPath> {
    move |chapter| Some(chapter).filter(|chapter| chapter.inside(project).is_file())
}

fn shows_a_chapter(panes: &Panes) -> bool {
    panes.all().iter().any(|pane| pane.chapter.is_some())
}

impl ComputerSettings {
    fn projects_by_time(&self) -> Vec<(u64, String)> {
        let settings = self.all().into_iter();
        let mut projects: Vec<(u64, String)> = settings
            .filter_map(|(key, time)| Some((time.as_u64()?, key.strip_prefix(RECENT)?.to_owned())))
            .collect();
        projects.sort_by(|one, other| other.cmp(one));
        projects
    }

    pub fn recent_projects(&self) -> Vec<PathBuf> {
        let projects = self.projects_by_time().into_iter();
        projects
            .map(|(_, project)| PathBuf::from(project))
            .filter(|project| project.is_dir())
            .take(MOST_SHOWN)
            .collect()
    }

    pub fn remember_project(&self, project: &Path) {
        let Some(name) = name_of(project) else {
            return;
        };
        let known = self.projects_by_time();
        let latest = known.first().map_or(0, |(time, _)| *time);
        let time = milliseconds_now().max(latest.saturating_add(1));
        self.set(&format!("{RECENT}{name}"), time.into());
        let others = known.iter().filter(|(_, other)| *other != name);
        for (_, forgotten) in others.skip(MOST_REMEMBERED - 1) {
            self.remove(&format!("{RECENT}{forgotten}"));
            self.remove(&format!("{VIEW}{forgotten}"));
        }
    }

    pub fn view_of(&self, project: &Path) -> Option<Panes> {
        let view = self.get(&format!("{VIEW}{}", name_of(project)?))?;
        let panes = Panes::from_json(&view, &mut chapter_in(project));
        Some(panes).filter(shows_a_chapter)
    }

    pub fn keep_view(&self, project: &Path, panes: &Panes) {
        let Some(name) = name_of(project) else {
            return;
        };
        let key = format!("{VIEW}{name}");
        if shows_a_chapter(panes) {
            self.set(&key, panes.to_json());
        } else {
            self.remove(&key);
        }
    }

    pub fn take_over_former_view(&self, project: &Path, former_state: &BTreeMap<String, String>) {
        let mut find = chapter_in(project);
        let splits = former_state.get(FORMER_SPLITS);
        let splits = splits.map(|splits| Panes::from_text(splits, &mut find));
        let panes = splits.filter(shows_a_chapter).unwrap_or_else(|| {
            let chapter = former_state.get(FORMER_CHAPTER);
            let chapter = chapter.and_then(|chapter| ProjectPath::new(chapter));
            Panes::plain(chapter.and_then(find))
        });
        self.keep_view(project, &panes);
    }
}
