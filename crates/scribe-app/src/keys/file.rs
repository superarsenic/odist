use super::Keys;
use gpui::App;
use scribe_commands::{Keymap, KeymapFile, Mistake, defaults_as_file};
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

pub const TIME_BETWEEN_LOOKS: Duration = Duration::from_secs(1);
const NAME: &str = "keymap.json";
const NAME_OF_DEFAULTS: &str = "keymap-defaults.json";
const MOST_BYTES_READ: u64 = (1 << 20) + 1;
const MOST_MISTAKES_TOLD: usize = 8;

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

#[derive(Debug, PartialEq)]
pub struct NewKeys {
    keymap: Option<Keymap>,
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
                keymap: Some(Keymap::default()),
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
        let file = File::open(&self.path).map_err(|error| error.to_string())?;
        let mut bytes = Vec::new();
        file.take(MOST_BYTES_READ)
            .read_to_end(&mut bytes)
            .map_err(|error| error.to_string())?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    fn unread(&self, reason: &str) -> NewKeys {
        let path = self.path.display();
        NewKeys {
            keymap: None,
            complaint: Some(format!(
                "{path} can't be read, so the keys stay as they were: {reason}"
            )),
        }
    }

    fn understood(&self, text: &str) -> NewKeys {
        match KeymapFile::read(text) {
            Ok(file) => {
                let (keymap, mistakes) = file.keymap(&[]);
                NewKeys {
                    keymap: Some(keymap),
                    complaint: complaint_about(&mistakes),
                }
            }
            Err(error) => self.unread(&error.to_string()),
        }
    }

    pub fn prepare_to_edit(&self) -> Result<PathBuf, String> {
        let describe = |error: std::io::Error| {
            let path = self.path.display();
            format!("{path} can't be written: {error}")
        };
        if let Some(folder) = self.path.parent() {
            fs::create_dir_all(folder).map_err(describe)?;
        }
        match File::create_new(&self.path) {
            Ok(mut file) => file
                .write_all(KeymapFile::default().write().as_bytes())
                .map_err(describe)?,
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(describe(error)),
        }
        let defaults = self.path.with_file_name(NAME_OF_DEFAULTS);
        fs::write(defaults, defaults_as_file()).map_err(describe)?;
        Ok(self.path.clone())
    }
}

impl NewKeys {
    pub fn use_in(&mut self, cx: &mut App) -> bool {
        let keymap = self.keymap.take();
        let is_new = keymap.is_some();
        if let Some(keymap) = keymap {
            cx.global_mut::<Keys>().keymap = Arc::new(keymap);
        }
        is_new
    }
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

fn complaint_about(mistakes: &[Mistake]) -> Option<String> {
    let mut lines: Vec<String> = mistakes
        .iter()
        .take(MOST_MISTAKES_TOLD)
        .map(ToString::to_string)
        .collect();
    let left_out = mistakes.len().saturating_sub(MOST_MISTAKES_TOLD);
    if left_out > 0 {
        lines.push(format!("… and {left_out} more"));
    }
    (!lines.is_empty()).then(|| format!("Everything else in {NAME} is used.\n{}", lines.join("\n")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use scribe_core::Id;

    const BOLD: &str = "editor.format.bold";

    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Self {
            Self(std::env::temp_dir().join(format!("scribe-keys-{}", Id::generate())))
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
        let keymap = file.look().unwrap().keymap.unwrap();
        assert_eq!(keymap.keys_of(BOLD, false), "F9");
        assert_eq!(file.look(), None);
        fs::remove_file(folder.0.join(NAME)).unwrap();
        assert_eq!(file.look().unwrap().keymap, Some(Keymap::default()));
        assert_eq!(file.look(), None);
    }

    #[test]
    fn a_broken_file_changes_no_keys_and_names_the_line() {
        let folder = Folder::new();
        folder.write("{\n \"shortcuts\": {\n oops");
        let found = KeyFile::in_folder(&folder.0).look().unwrap();
        assert_eq!(found.keymap, None);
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
