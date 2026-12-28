use super::Keys;
use gpui::App;
use odist_commands::{DEFAULT_LEADER, KeymapFile, Problem, Shortcut, defaults_as_file};
use odist_vim::Mappings;
use serde_json::{Map, Value};
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime};

pub const TIME_BETWEEN_LOOKS: Duration = Duration::from_secs(1);
const NAME: &str = "keymap.json";
const WHILE_WRITING: &str = ".new";
const NAME_OF_MAPPINGS: &str = "vimrc.txt";
const FIRST_MAPPINGS: &str = include_str!("vimrc.txt");
const NAME_OF_DEFAULTS: &str = "keymap-defaults.json";
const MOST_BYTES_READ: u64 = (1 << 20) + 1;
const MOST_MISTAKES_TOLD: usize = 8;

static CHANGING: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Seen {
    #[default]
    Nothing,
    Missing,
    File {
        changed: Option<SystemTime>,
        length: u64,
    },
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct KeyFile {
    path: PathBuf,
    seen: Seen,
}

#[derive(Clone, Debug)]
pub struct MappingsFile {
    path: PathBuf,
    seen: Seen,
}

#[derive(Debug, PartialEq)]
pub struct NewMappings {
    text: Option<String>,
    pub complaint: Option<String>,
}

#[derive(Debug, PartialEq)]
pub struct NewKeys {
    file: Option<KeymapFile>,
    pub complaint: Option<String>,
}

impl KeyFile {
    pub fn in_folder(folder: &Path) -> Self {
        Self {
            path: folder.join(NAME),
            seen: Seen::default(),
        }
    }

    pub fn look(&mut self) -> Option<NewKeys> {
        let seen = seen_at(&self.path);
        if seen == self.seen {
            return None;
        }
        let was_unread = self.seen == Seen::Nothing;
        self.seen = seen;
        match &self.seen {
            Seen::Missing if was_unread => None,
            Seen::Nothing | Seen::Missing => Some(NewKeys {
                file: Some(KeymapFile::default()),
                complaint: None,
            }),
            Seen::Failed(reason) => Some(self.unread(reason)),
            Seen::File { .. } => Some(match self.text() {
                Ok(text) => self.understood(&text),
                Err(reason) => self.unread(&reason),
            }),
        }
    }

    fn text(&self) -> Result<String, String> {
        text_at(&self.path)
    }

    fn unread(&self, reason: &str) -> NewKeys {
        let path = self.path.display();
        NewKeys {
            file: None,
            complaint: Some(format!(
                "{path} can't be read, so the keys stay as they were: {reason}"
            )),
        }
    }

    fn understood(&self, text: &str) -> NewKeys {
        match KeymapFile::read(text) {
            Ok(file) => {
                let (_, mistakes) = file.keymap(&[]);
                NewKeys {
                    file: Some(file),
                    complaint: complaint_about(NAME, &mistakes),
                }
            }
            Err(error) => self.unread(&error.to_string()),
        }
    }

    pub fn assign(&self, command: &str, shortcuts: &[Shortcut]) -> Result<KeymapFile, String> {
        self.change(|file| file.set_shortcuts(command, shortcuts))
    }

    pub fn change(
        &self,
        change: impl FnOnce(&mut KeymapFile) -> Result<(), Problem>,
    ) -> Result<KeymapFile, String> {
        let _alone = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
        let path = fs::canonicalize(&self.path).unwrap_or_else(|_| self.path.clone());
        let unchanged = |reason: String| format!("{NAME} can't be changed: {reason}");
        let mut file = if seen_at(&path) == Seen::Missing {
            KeymapFile::default()
        } else {
            let text = self.text().map_err(unchanged)?;
            KeymapFile::read(&text).map_err(|error| unchanged(error.to_string()))?
        };
        change(&mut file).map_err(|problem| unchanged(problem.to_string()))?;
        replace(&path, &file.write()).map_err(|error| unchanged(error.to_string()))?;
        Ok(file)
    }

    pub fn content(&self) -> Result<Option<Map<String, Value>>, String> {
        if seen_at(&self.path) == Seen::Missing {
            return Ok(None);
        }
        let unread = |reason: String| format!("{NAME} can't be read: {reason}");
        let text = self.text().map_err(unread)?;
        let file = KeymapFile::read(&text).map_err(|error| unread(error.to_string()))?;
        Ok(Some(file.content().clone()))
    }

    pub fn use_content(&self, content: Map<String, Value>) -> Result<(), String> {
        let _alone = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
        let path = fs::canonicalize(&self.path).unwrap_or_else(|_| self.path.clone());
        replace(&path, &KeymapFile::of_content(content).write())
            .map_err(|error| format!("{NAME} can't be changed: {error}"))
    }

    pub fn prepare_to_edit(&self) -> Result<PathBuf, String> {
        let describe = |error: std::io::Error| {
            let path = self.path.display();
            format!("{path} can't be written: {error}")
        };
        create_missing(&self.path, &KeymapFile::default().write()).map_err(describe)?;
        let defaults = self.path.with_file_name(NAME_OF_DEFAULTS);
        fs::write(defaults, defaults_as_file()).map_err(describe)?;
        Ok(self.path.clone())
    }
}

impl MappingsFile {
    pub fn in_folder(folder: &Path) -> Self {
        Self {
            path: folder.join(NAME_OF_MAPPINGS),
            seen: Seen::default(),
        }
    }

    pub fn look(&mut self) -> Option<NewMappings> {
        let seen = seen_at(&self.path);
        if seen == self.seen {
            return None;
        }
        let was_unread = self.seen == Seen::Nothing;
        self.seen = seen;
        let text = match &self.seen {
            Seen::Missing if was_unread => return None,
            Seen::Nothing | Seen::Missing => Ok(String::new()),
            Seen::Failed(reason) => Err(reason.clone()),
            Seen::File { .. } => text_at(&self.path),
        };
        Some(match text {
            Ok(text) => {
                let (_, mistakes) = Mappings::read(&text, Some(DEFAULT_LEADER));
                NewMappings {
                    text: Some(text),
                    complaint: complaint_about(NAME_OF_MAPPINGS, &mistakes),
                }
            }
            Err(reason) => NewMappings {
                text: None,
                complaint: Some(format!(
                    "{} can't be read, so the mappings stay as they were: {reason}",
                    self.path.display()
                )),
            },
        })
    }

    pub fn content(&self) -> Result<Option<String>, String> {
        if seen_at(&self.path) == Seen::Missing {
            return Ok(None);
        }
        let text = text_at(&self.path);
        text.map(Some)
            .map_err(|reason| format!("{NAME_OF_MAPPINGS} can't be read: {reason}"))
    }

    pub fn use_content(&self, text: &str) -> Result<(), String> {
        let _alone = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
        let path = fs::canonicalize(&self.path).unwrap_or_else(|_| self.path.clone());
        replace(&path, text)
            .map_err(|error| format!("{NAME_OF_MAPPINGS} can't be changed: {error}"))
    }

    pub fn prepare_to_edit(&self) -> Result<PathBuf, String> {
        create_missing(&self.path, FIRST_MAPPINGS)
            .map_err(|error| format!("{} can't be written: {error}", self.path.display()))?;
        Ok(self.path.clone())
    }
}

impl NewMappings {
    pub fn use_in(&mut self, cx: &mut App) -> bool {
        let text = self.text.take();
        let is_new = text.is_some();
        if let Some(text) = text {
            cx.global_mut::<Keys>().use_mappings(text);
        }
        is_new
    }
}

impl NewKeys {
    pub fn use_in(&mut self, cx: &mut App) -> bool {
        let file = self.file.take();
        let is_new = file.is_some();
        if let Some(file) = file {
            cx.global_mut::<Keys>().use_file(file);
        }
        is_new
    }
}

fn text_at(path: &Path) -> Result<String, String> {
    let file = File::open(path).map_err(|error| error.to_string())?;
    let mut bytes = Vec::new();
    file.take(MOST_BYTES_READ)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn create_missing(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    match File::create_new(path) {
        Ok(mut file) => file.write_all(text.as_bytes()),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => Ok(()),
        Err(error) => Err(error),
    }
}

fn replace(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(WHILE_WRITING);
    let unfinished = path.with_file_name(name);
    let mut file = File::create(&unfinished)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    drop(file);
    fs::rename(&unfinished, path)
}

fn seen_at(path: &Path) -> Seen {
    match fs::metadata(path) {
        Ok(found) => Seen::File {
            changed: found.modified().ok(),
            length: found.len(),
        },
        Err(error) if error.kind() == ErrorKind::NotFound => Seen::Missing,
        Err(error) => Seen::Failed(error.to_string()),
    }
}

fn complaint_about(name: &str, mistakes: &[impl ToString]) -> Option<String> {
    let mut lines: Vec<String> = mistakes
        .iter()
        .take(MOST_MISTAKES_TOLD)
        .map(ToString::to_string)
        .collect();
    let left_out = mistakes.len().saturating_sub(MOST_MISTAKES_TOLD);
    if left_out > 0 {
        lines.push(format!("… and {left_out} more"));
    }
    (!lines.is_empty()).then(|| format!("Everything else in {name} is used.\n{}", lines.join("\n")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use odist_commands::Keymap;
    use odist_core::Id;

    const BOLD: &str = "editor.format.bold";

    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Self {
            Self(std::env::temp_dir().join(format!("odist-keys-{}", Id::generate())))
        }

        fn write(&self, text: &str) {
            fs::create_dir_all(&self.0).unwrap();
            fs::write(self.0.join(NAME), text).unwrap();
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).ok();
        }
    }

    #[test]
    fn a_file_is_read_once_and_again_after_a_change() {
        let folder = Folder::new();
        let mut file = KeyFile::in_folder(&folder.0);
        assert_eq!(file.look(), None);
        folder.write(r#"{"shortcuts": {"editor.format.bold": "F9"}}"#);
        let (keymap, _) = file.look().unwrap().file.unwrap().keymap(&[]);
        assert_eq!(keymap.keys_of(BOLD, false), "F9");
        assert_eq!(file.look(), None);
        fs::remove_file(folder.0.join(NAME)).unwrap();
        let (keymap, _) = file.look().unwrap().file.unwrap().keymap(&[]);
        assert_eq!(keymap, Keymap::default());
        assert_eq!(file.look(), None);
    }

    #[test]
    fn a_shortcut_is_written_beside_what_the_file_holds() {
        let folder = Folder::new();
        let file = KeyFile::in_folder(&folder.0);
        let strong = "editor.character.apply.strong";
        let keys: Shortcut = "Ctrl+Alt+Y".parse().unwrap();
        file.assign(strong, std::slice::from_ref(&keys)).unwrap();
        let written = || fs::read_to_string(folder.0.join(NAME)).unwrap();
        assert!(written().contains(strong));
        folder.write(r#"{"leader": ",", "own": 1, "shortcuts": {"editor.format.bold": "F9"}}"#);
        let changed = file.assign(strong, &[keys]).unwrap();
        assert_eq!(changed.keymap(&[]).0.keys_of(strong, false), "Ctrl+Alt+Y");
        for kept in ["\"own\": 1", "\"leader\": \",\"", "F9", strong] {
            assert!(written().contains(kept), "{kept}");
        }
        assert!(!folder.0.join("keymap.json.new").exists());
    }

    #[test]
    fn a_file_that_cannot_be_read_is_not_written_over() {
        let folder = Folder::new();
        folder.write("{ oops");
        let keys: Shortcut = "F9".parse().unwrap();
        let refused = KeyFile::in_folder(&folder.0).assign(BOLD, &[keys]);
        assert!(refused.unwrap_err().contains(NAME));
        assert_eq!(fs::read_to_string(folder.0.join(NAME)).unwrap(), "{ oops");
    }

    #[test]
    fn a_broken_file_changes_no_keys_and_names_the_line() {
        let folder = Folder::new();
        folder.write("{\n \"shortcuts\": {\n oops");
        let found = KeyFile::in_folder(&folder.0).look().unwrap();
        assert_eq!(found.file, None);
        assert!(found.complaint.unwrap().contains("line 3"));
    }

    #[test]
    fn many_mistakes_are_not_all_told() {
        let folder = Folder::new();
        let entries: Vec<String> = (0..20).map(|n| format!("\"no.such{n}\": \"F9\"")).collect();
        folder.write(&format!("{{\"shortcuts\": {{{}}}}}", entries.join(",\n")));
        let complaint = KeyFile::in_folder(&folder.0).look().unwrap().complaint;
        let complaint = complaint.unwrap();
        assert!(complaint.contains("no.such0") && complaint.contains("… and 12 more"));
        assert!(!complaint.contains("no.such9"));
    }

    #[test]
    fn preparing_to_edit_never_overwrites_the_file() {
        let folder = Folder::new();
        let file = KeyFile::in_folder(&folder.0);
        let path = file.prepare_to_edit().unwrap();
        assert!(fs::read_to_string(&path).unwrap().contains("\"Space\""));
        let defaults = fs::read_to_string(folder.0.join(NAME_OF_DEFAULTS)).unwrap();
        assert!(defaults.contains(BOLD));
        folder.write("mine");
        file.prepare_to_edit().unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "mine");
    }
}
