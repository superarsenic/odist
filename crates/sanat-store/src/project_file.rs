use crate::StoreError;
use crate::files::{self, draft_beside, free_name, if_present, with_suffix};
use crate::project_text::{ProjectText, SettingChanges, Settings, SettingsKind};
use crate::sidecars::place;
use crate::work_folder_lock::WorkFolderLock;
use crate::working_copy::{key_of, resolved_path};
use sanat_core::Id;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const PROJECT_FILE_NAME: &str = "project.sanat-project";
pub const FORMER_PROJECT_FILE_NAME: &str = "project.scribe-project";

const PENDING_SUFFIX: &str = ".settings";
const LAST_GOOD_SUFFIX: &str = ".last-good";
const PREVIOUS_SUFFIX: &str = ".previous";
const LOCK_SUFFIX: &str = ".lock";
const DAMAGED: &str = "damaged";
const ATTEMPTS: u32 = 3;

pub struct ProjectFile {
    path: PathBuf,
    work_folder: PathBuf,
    key: String,
    waiting: SettingChanges,
    pending_file: Option<PathBuf>,
    kind: SettingsKind,
    text: ProjectText,
}

pub fn project_file_in(folder: &Path) -> PathBuf {
    let former = folder.join(FORMER_PROJECT_FILE_NAME);
    let today = folder.join(PROJECT_FILE_NAME);
    let is_there = |path: &Path| path.symlink_metadata().is_ok();
    if !is_there(&today) && is_there(&former) {
        former
    } else {
        today
    }
}

pub(crate) fn is_project_file_name(path: &Path) -> bool {
    [PROJECT_FILE_NAME, FORMER_PROJECT_FILE_NAME]
        .iter()
        .any(|name| path == Path::new(name))
}

fn pending_text(changes: &SettingChanges) -> String {
    let entries = changes.iter().map(|(key, change)| {
        let change: Vec<&Value> = change.iter().collect();
        (key.clone(), json!(change))
    });
    Value::Object(entries.collect()).to_string()
}

fn read_pending(path: &Path) -> Option<SettingChanges> {
    let entries: BTreeMap<String, Vec<Value>> =
        serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    let changes = entries.into_iter();
    Some(
        changes
            .map(|(key, change)| (key, change.into_iter().next()))
            .collect(),
    )
}

pub fn last_good_settings(
    path: &Path,
    work_folder: &Path,
    kind: SettingsKind,
) -> Result<Option<Settings>, StoreError> {
    let file = ProjectFile::at(path, work_folder, kind)?;
    let kept = if_present(fs::read(file.last_good()))?;
    let kept = kept
        .map(|bytes| ProjectText::parse(&bytes, kind))
        .transpose()?;
    Ok(kept.map(|text| text.settings()))
}

pub fn restore_last_good(
    path: &Path,
    work_folder: &Path,
    kind: SettingsKind,
) -> Result<(ProjectFile, Option<PathBuf>), StoreError> {
    let mut file = ProjectFile::at(path, work_folder, kind)?;
    let _lock = file.lock()?;
    file.text = ProjectText::parse(&fs::read(file.last_good())?, kind)?;
    let set_aside = match file.set_aside() {
        Err(StoreError::Missing) => None,
        set_aside => Some(set_aside?),
    };
    if !file.write(&file.text.to_bytes()?, None)? {
        return Err(StoreError::AlreadyExists);
    }
    Ok((file, set_aside))
}

pub fn set_settings_aside(
    path: &Path,
    work_folder: &Path,
    kind: SettingsKind,
) -> Result<PathBuf, StoreError> {
    let file = ProjectFile::at(path, work_folder, kind)?;
    let _lock = file.lock()?;
    file.set_aside()
}

impl ProjectFile {
    fn at(path: &Path, work_folder: &Path, kind: SettingsKind) -> Result<Self, StoreError> {
        let path = resolved_path(path)?;
        let name = path.to_str();
        let name = name.ok_or_else(|| StoreError::Unreachable("its name".to_owned()))?;
        Ok(Self {
            key: key_of(name),
            work_folder: std::path::absolute(work_folder)?,
            waiting: SettingChanges::new(),
            pending_file: None,
            kind,
            text: ProjectText::empty(kind),
            path,
        })
    }

    pub fn create(
        path: &Path,
        work_folder: &Path,
        settings: &Settings,
        kind: SettingsKind,
    ) -> Result<Self, StoreError> {
        let mut file = Self::at(path, work_folder, kind)?;
        file.text = ProjectText::with(settings, kind)?;
        let _lock = file.lock()?;
        let bytes = file.text.to_bytes()?;
        if file.path.symlink_metadata().is_ok() || !file.write(&bytes, None)? {
            return Err(StoreError::AlreadyExists);
        }
        file.start_afresh(&bytes)?;
        Ok(file)
    }

    pub(crate) fn placed(
        path: &Path,
        work_folder: &Path,
        kind: SettingsKind,
    ) -> Result<(), StoreError> {
        let file = Self::at(path, work_folder, kind)?;
        let _lock = file.lock()?;
        file.start_afresh(&fs::read(&file.path)?)
    }

    fn set_aside(&self) -> Result<PathBuf, StoreError> {
        let bytes = fs::read(&self.path)?;
        match ProjectText::parse(&bytes, self.kind) {
            Ok(_) => return Err(StoreError::AlreadyExists),
            Err(StoreError::Unreadable(_)) => {}
            Err(StoreError::NotASanatFile) if SettingsKind::named_in(&bytes).is_none() => {}
            Err(error) => return Err(error),
        }
        let aside = free_name(&self.path, DAMAGED);
        files::rename(&self.path, &aside)?;
        Ok(aside)
    }

    fn start_afresh(&self, bytes: &[u8]) -> Result<(), StoreError> {
        self.forget(&self.pending_files()?);
        let kept = self.last_good();
        if kept.exists() {
            files::rename(&kept, &with_suffix(&kept, PREVIOUS_SUFFIX)).ok();
        }
        self.keep_as_last_good(bytes);
        Ok(())
    }

    pub fn open(path: &Path, work_folder: &Path, kind: SettingsKind) -> Result<Self, StoreError> {
        let mut file = Self::at(path, work_folder, kind)?;
        let bytes = fs::read(&file.path)?;
        file.text = ProjectText::parse(&bytes, kind)?;
        if file.exchange(&SettingChanges::new()).is_err() {
            file.keep_as_last_good(&bytes);
        }
        Ok(file)
    }

    pub fn settings(&self) -> Settings {
        self.text.settings()
    }

    pub fn unreadable_settings(&self) -> Vec<String> {
        self.text.unreadable_settings()
    }

    pub fn exchange(&mut self, changes: &SettingChanges) -> Result<Settings, StoreError> {
        self.keep_until_merged(changes)?;
        let _lock = self.lock()?;
        let left = self.pending_files()?.into_iter();
        let left: Vec<(PathBuf, SettingChanges)> = left
            .filter_map(|file| Some((file.clone(), read_pending(&file)?)))
            .collect();
        let mut all = SettingChanges::new();
        for (_, changes) in &left {
            all.extend(changes.clone());
        }
        all.extend(self.waiting.clone());
        self.text = self.merge(&all)?;
        let mut done: Vec<PathBuf> = left.into_iter().map(|(file, _)| file).collect();
        done.extend(self.pending_file.take());
        self.waiting.clear();
        self.forget(&done);
        Ok(self.settings())
    }

    fn keep_until_merged(&mut self, changes: &SettingChanges) -> Result<(), StoreError> {
        let mut waiting = self.waiting.clone();
        waiting.extend(changes.clone());
        if waiting == self.waiting && (waiting.is_empty() || self.pending_file.is_some()) {
            return Ok(());
        }
        let name = format!("{}.{}{PENDING_SUFFIX}", self.key, Id::generate());
        let file = self.work_folder.join(name);
        fs::create_dir_all(&self.work_folder)?;
        files::write_durably(&file, pending_text(&waiting).as_bytes())?;
        self.waiting = waiting;
        let earlier = self.pending_file.replace(file);
        self.forget(earlier.as_slice());
        Ok(())
    }

    fn merge(&self, changes: &SettingChanges) -> Result<ProjectText, StoreError> {
        for _ in 0..ATTEMPTS {
            let present = if_present(fs::read(&self.path))?;
            let text = match &present {
                Some(bytes) => ProjectText::parse(bytes, self.kind)?,
                None => self.text.clone(),
            };
            let mut merged = text.clone();
            merged.change(changes)?;
            if let Some(bytes) = present.as_ref().filter(|_| merged == text) {
                self.keep_as_last_good(bytes);
                return Ok(merged);
            }
            let bytes = merged.to_bytes()?;
            if self.write(&bytes, present.as_deref())? {
                self.keep_as_last_good(&bytes);
                return Ok(merged);
            }
        }
        Err(StoreError::InUse)
    }

    fn write(&self, bytes: &[u8], expected: Option<&[u8]>) -> Result<bool, StoreError> {
        let metadata = if_present(self.path.metadata())?;
        if metadata.is_some_and(|file| file.permissions().readonly()) {
            return Err(StoreError::ReadOnly);
        }
        let draft = draft_beside(&self.path);
        let written = files::write_and_sync(&draft, bytes).and_then(|()| {
            let is_expected = if_present(fs::read(&self.path))?.as_deref() == expected;
            if is_expected && fs::read(&draft)? == bytes {
                place(&draft, &self.path)?;
                return Ok(true);
            }
            Ok(false)
        });
        if !matches!(written, Ok(true)) {
            fs::remove_file(&draft).ok();
        }
        Ok(written?)
    }

    fn keep_as_last_good(&self, bytes: &[u8]) {
        let is_sound = ProjectText::parse(bytes, self.kind)
            .is_ok_and(|text| text.unreadable_settings().is_empty());
        let file = self.last_good();
        if is_sound && fs::read(&file).ok().as_deref() != Some(bytes) {
            let kept = fs::create_dir_all(&self.work_folder)
                .and_then(|()| files::write_durably(&file, bytes));
            if let Err(error) = kept {
                tracing::warn!(%error, "the project settings could not be kept as a copy");
            }
        }
    }

    fn lock(&self) -> Result<WorkFolderLock, StoreError> {
        WorkFolderLock::named(&self.work_folder, &format!("{}{LOCK_SUFFIX}", self.key))
    }

    fn last_good(&self) -> PathBuf {
        self.work_folder
            .join(format!("{}{LAST_GOOD_SUFFIX}", self.key))
    }

    fn pending_files(&self) -> io::Result<Vec<PathBuf>> {
        let mut found = Vec::new();
        for entry in fs::read_dir(&self.work_folder)? {
            let entry = entry?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with(&self.key) && name.ends_with(PENDING_SUFFIX) {
                found.push(entry.path());
            }
        }
        found.sort();
        Ok(found)
    }

    fn forget(&self, pending: &[PathBuf]) {
        for file in pending {
            files::remove(file).ok();
        }
    }
}
