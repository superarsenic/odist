use scribe_core::Id;
use scribe_store::{ProjectFile, ProjectPace, ProjectStore, Settings, SettingsKind, StoreError};
use scribe_workspace::ProjectPath;
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

const FILE: &str = "memory.json";
const RECENT_PROJECTS: &str = "recentProjects";
const OPEN_CHAPTERS: &str = "openChapters";
const AUTHOR: &str = "author";
const KIND: SettingsKind = SettingsKind::Preferences;
const MOST_PROJECTS: usize = 10;

pub struct Memory {
    store: Option<ProjectStore>,
    unsaved: Settings,
}

impl Memory {
    pub fn open(data: &Path, work_folder: &Path) -> Self {
        let store = store_in(data, work_folder);
        let store = store.map_err(|error| {
            eprintln!("What this computer remembers could not be read: {error}");
        });
        Self {
            store: store.ok(),
            unsaved: Settings::new(),
        }
    }

    fn get(&self, key: &str) -> Option<Value> {
        match &self.store {
            Some(store) => store.setting(key),
            None => self.unsaved.get(key).cloned(),
        }
    }

    fn set(&mut self, key: &str, value: Value) {
        match &self.store {
            Some(store) => store.set(key, value),
            None => {
                self.unsaved.insert(key.to_owned(), value);
            }
        }
    }

    pub fn author(&mut self) -> Id {
        let known = self.get(AUTHOR);
        let known = known.as_ref().and_then(Value::as_str).and_then(Id::parse);
        known.unwrap_or_else(|| {
            let author = Id::generate();
            self.set(AUTHOR, json!(author.to_string()));
            author
        })
    }

    pub fn recent_projects(&self) -> Vec<PathBuf> {
        let recent = self.get(RECENT_PROJECTS);
        let recent = recent.as_ref().and_then(Value::as_array);
        let folders = recent.into_iter().flatten().filter_map(Value::as_str);
        folders.map(PathBuf::from).collect()
    }

    pub fn remember_project(&mut self, folder: &Path) {
        let mut recent = self.recent_projects();
        recent.retain(|known| known != folder);
        recent.insert(0, folder.to_owned());
        recent.truncate(MOST_PROJECTS);
        let recent: Vec<&str> = recent.iter().filter_map(|folder| folder.to_str()).collect();
        self.set(RECENT_PROJECTS, json!(recent));
    }

    fn open_chapters(&self) -> Map<String, Value> {
        match self.get(OPEN_CHAPTERS) {
            Some(Value::Object(chapters)) => chapters,
            _ => Map::new(),
        }
    }

    pub fn open_chapter(&self, project: &Path) -> Option<ProjectPath> {
        let chapters = self.open_chapters();
        ProjectPath::new(chapters.get(project.to_str()?)?.as_str()?)
    }

    pub fn remember_chapter(&mut self, project: &Path, chapter: &ProjectPath) {
        let Some(project) = project.to_str() else {
            return;
        };
        let recent = self.recent_projects();
        let mut chapters = self.open_chapters();
        chapters.retain(|known, _| recent.iter().any(|folder| folder == Path::new(known)));
        chapters.insert(project.to_owned(), json!(chapter.as_str()));
        self.set(OPEN_CHAPTERS, Value::Object(chapters));
    }

    pub fn close(&mut self) {
        if let Some(store) = self.store.take()
            && let Err(error) = store.close()
        {
            eprintln!("What this computer remembers could not be saved: {error}");
        }
    }
}

fn store_in(data: &Path, work_folder: &Path) -> Result<ProjectStore, StoreError> {
    std::fs::create_dir_all(data)?;
    let path = data.join(FILE);
    let file = match ProjectFile::open(&path, work_folder, KIND) {
        Err(StoreError::Missing) => ProjectFile::create(&path, work_folder, &Settings::new(), KIND),
        opened => opened,
    }?;
    ProjectStore::new(file, ProjectPace::default(), || {})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_computer_remembers_its_projects_chapters_and_author() {
        let data = std::env::temp_dir().join(format!("scribe-memory-{}", Id::generate()));
        let work = data.join("work");
        let folder = |number: usize| data.join(format!("Bücher {number}"));
        let chapter = ProjectPath::new("Part/One.scribe").unwrap();
        let mut memory = Memory::open(&data, &work);
        let author = memory.author();
        for number in (0..12).chain([5]) {
            memory.remember_project(&folder(number));
        }
        memory.remember_chapter(&folder(5), &chapter);
        memory.close();
        let mut memory = Memory::open(&data, &work);
        assert_eq!(memory.author(), author);
        let recent = memory.recent_projects();
        assert_eq!(recent[..3], [folder(5), folder(11), folder(10)]);
        assert_eq!(recent.len(), MOST_PROJECTS);
        assert_eq!(memory.open_chapter(&folder(5)), Some(chapter));
        assert_eq!(memory.open_chapter(&folder(11)), None);
        memory.close();
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn a_damaged_memory_is_left_alone_and_nothing_fails() {
        let data = std::env::temp_dir().join(format!("scribe-memory-{}", Id::generate()));
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(data.join(FILE), "{").unwrap();
        let mut memory = Memory::open(&data, &data.join("work"));
        let author = memory.author();
        memory.remember_project(&data);
        assert_eq!(memory.author(), author);
        assert_eq!(memory.recent_projects(), vec![data.clone()]);
        memory.close();
        assert_eq!(std::fs::read_to_string(data.join(FILE)).unwrap(), "{");
        std::fs::remove_dir_all(data).unwrap();
    }
}
