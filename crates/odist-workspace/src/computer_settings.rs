use odist_store::{
    ProjectFile, ProjectPace, ProjectStore, Settings, SettingsKind, StoreError, last_good_settings,
    restore_last_good, set_settings_aside,
};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use thiserror::Error;

const FILE: &str = "preferences.json";
const KIND: SettingsKind = SettingsKind::Preferences;
const ATTEMPTS: u32 = 5;

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum PreferencesNotice {
    #[error("The preferences were damaged. The last good version is used again.")]
    Restored { damaged: Option<PathBuf> },
    #[error("The preferences were damaged. Odist starts with the usual ones.")]
    StartedAfresh { damaged: PathBuf },
    #[error("The preferences cannot be used: {0}. Changes last until Odist is closed.")]
    NotKept(StoreError),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChangedElsewhere {
    pub preferences: bool,
    pub recent_projects: bool,
}

#[must_use = "dropping it hides settings that could not be saved; call close"]
pub struct ComputerSettings {
    kept: Kept,
}

enum Kept {
    InFile(ProjectStore),
    InMemory(Mutex<Settings>, StoreError),
}

struct Place {
    path: PathBuf,
    work_folder: PathBuf,
}

type Opened = (ProjectFile, Option<PreferencesNotice>);

fn locked(settings: &Mutex<Settings>) -> MutexGuard<'_, Settings> {
    settings.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Place {
    fn open(&self) -> Result<Opened, StoreError> {
        if let Some(folder) = self.path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let mut damaged = None;
        let mut must_repair = false;
        for _ in 0..ATTEMPTS {
            let opened = match ProjectFile::open(&self.path, &self.work_folder, KIND) {
                Ok(file) => Ok((file, None)),
                Err(StoreError::Missing) if !must_repair => self.create(),
                Err(
                    StoreError::Missing | StoreError::Unreadable(_) | StoreError::NotAnOdistFile,
                ) => {
                    must_repair = true;
                    self.repair(&mut damaged)
                }
                Err(error) => Err(error),
            };
            match opened {
                Err(StoreError::AlreadyExists | StoreError::Missing) => {}
                Ok((file, notice)) => {
                    let afresh = |damaged| PreferencesNotice::StartedAfresh { damaged };
                    return Ok((file, notice.or(damaged.map(afresh))));
                }
                Err(error) => return Err(error),
            }
        }
        Err(StoreError::InUse)
    }

    fn create(&self) -> Result<Opened, StoreError> {
        let file = ProjectFile::create(&self.path, &self.work_folder, &Settings::new(), KIND)?;
        Ok((file, None))
    }

    fn repair(&self, damaged: &mut Option<PathBuf>) -> Result<Opened, StoreError> {
        if let Ok((file, aside)) = restore_last_good(&self.path, &self.work_folder, KIND) {
            let damaged = aside.or(damaged.take());
            return Ok((file, Some(PreferencesNotice::Restored { damaged })));
        }
        match set_settings_aside(&self.path, &self.work_folder, KIND) {
            Ok(aside) => *damaged = Some(aside),
            Err(StoreError::Missing) => {}
            Err(error) => return Err(error),
        }
        self.create()
    }

    fn last_good(&self) -> Settings {
        let kept = last_good_settings(&self.path, &self.work_folder, KIND);
        kept.ok().flatten().unwrap_or_default()
    }
}

impl ComputerSettings {
    pub fn open(
        data_folder: &Path,
        work_folder: &Path,
        changed: impl Fn() + Send + Sync + 'static,
    ) -> (Self, Option<PreferencesNotice>) {
        let place = Place {
            path: data_folder.join(FILE),
            work_folder: work_folder.to_owned(),
        };
        let opened = place.open().and_then(|(file, notice)| {
            let store = ProjectStore::new(file, ProjectPace::default(), changed)?;
            Ok((store, notice))
        });
        match opened {
            Ok((store, notice)) => (
                Self {
                    kept: Kept::InFile(store),
                },
                notice,
            ),
            Err(error) => (
                Self {
                    kept: Kept::InMemory(Mutex::new(place.last_good()), error.clone()),
                },
                Some(PreferencesNotice::NotKept(error)),
            ),
        }
    }

    pub(crate) fn read_once(data_folder: &Path, work_folder: &Path) -> Settings {
        let file = ProjectFile::open(&data_folder.join(FILE), work_folder, KIND);
        file.map(|file| file.settings()).unwrap_or_default()
    }

    pub(crate) fn get(&self, key: &str) -> Option<Value> {
        match &self.kept {
            Kept::InFile(store) => store.setting(key),
            Kept::InMemory(settings, _) => locked(settings).get(key).cloned(),
        }
    }

    pub(crate) fn all(&self) -> Settings {
        match &self.kept {
            Kept::InFile(store) => store.settings(),
            Kept::InMemory(settings, _) => locked(settings).clone(),
        }
    }

    pub(crate) fn set(&self, key: &str, value: Value) {
        match &self.kept {
            Kept::InFile(store) => store.set(key, value),
            Kept::InMemory(settings, _) => {
                locked(settings).insert(key.to_owned(), value);
            }
        }
    }

    pub(crate) fn remove(&self, key: &str) {
        match &self.kept {
            Kept::InFile(store) => store.remove(key),
            Kept::InMemory(settings, _) => {
                locked(settings).remove(key);
            }
        }
    }

    pub fn problem(&self) -> Option<StoreError> {
        match &self.kept {
            Kept::InFile(store) => store.status().problem,
            Kept::InMemory(_, error) => Some(error.clone()),
        }
    }

    pub fn read_again(&self) {
        if let Kept::InFile(store) = &self.kept {
            store.read_again();
        }
    }

    pub fn take_changed_elsewhere(&self) -> ChangedElsewhere {
        let mut changed = ChangedElsewhere::default();
        if let Kept::InFile(store) = &self.kept {
            for key in store.take_changed_elsewhere() {
                if key.starts_with(crate::known_projects::RECENT) {
                    changed.recent_projects = true;
                } else if !key.starts_with(crate::known_projects::VIEW) {
                    changed.preferences = true;
                }
            }
        }
        changed
    }

    pub fn start_closing(&self) {
        if let Kept::InFile(store) = &self.kept {
            store.start_closing();
        }
    }

    pub fn is_ready_to_close(&self) -> bool {
        match &self.kept {
            Kept::InFile(store) => store.is_ready_to_close(),
            Kept::InMemory(..) => true,
        }
    }

    pub fn close(self) -> Result<(), StoreError> {
        match self.kept {
            Kept::InFile(store) => store.close(),
            Kept::InMemory(..) => Ok(()),
        }
    }
}
