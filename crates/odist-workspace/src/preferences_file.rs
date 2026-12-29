use crate::ComputerSettings;
use crate::extensions::COMMUNITY;
use crate::known_projects::{RECENT, VIEW};
use crate::preferences::OWN_WORDS;
use odist_store::Settings;
use serde_json::{Map, Value, json};
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use thiserror::Error;

const FORMAT: &str = "odist-preferences";
const VERSION: u64 = 1;
const PREFERENCES: &str = "preferences";
const KEYS: &str = "keys";
const MAPPINGS: &str = "vimMappings";
const MOST_BYTES: u64 = 4 << 20;
const AUTHOR: &str = "author/";
const NOT_SHARED: [&str; 5] = [RECENT, VIEW, AUTHOR, COMMUNITY, OWN_WORDS];

#[derive(Debug, Error)]
pub enum PreferencesFileError {
    #[error("This file holds no preferences of Odist.")]
    NotPreferences,
    #[error("A newer version of Odist made this file.")]
    Newer,
    #[error("The file is too large to hold preferences.")]
    TooLarge,
    #[error(transparent)]
    Io(#[from] io::Error),
}

#[derive(Clone, Debug, PartialEq)]
pub struct PreferencesFile {
    preferences: Settings,
    pub keys: Option<Map<String, Value>>,
    pub mappings: Option<String>,
}

fn is_shared(key: &str) -> bool {
    !NOT_SHARED.iter().any(|start| key.starts_with(start))
}

impl PreferencesFile {
    pub fn read(file: &Path) -> Result<Self, PreferencesFileError> {
        let mut bytes = Vec::new();
        File::open(file)?
            .take(MOST_BYTES + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MOST_BYTES {
            return Err(PreferencesFileError::TooLarge);
        }
        Self::understood(&bytes)
    }

    fn understood(bytes: &[u8]) -> Result<Self, PreferencesFileError> {
        let refused = || PreferencesFileError::NotPreferences;
        let mut value: Value = serde_json::from_slice(bytes).map_err(|_| refused())?;
        if value.get("format").and_then(Value::as_str) != Some(FORMAT) {
            return Err(refused());
        }
        match value.get("version").and_then(Value::as_u64) {
            Some(VERSION) => {}
            Some(version) if version > VERSION => return Err(PreferencesFileError::Newer),
            _ => return Err(refused()),
        }
        let mut part = |name| value.get_mut(name).map(Value::take);
        let Some(Value::Object(preferences)) = part(PREFERENCES) else {
            return Err(refused());
        };
        let keys = match part(KEYS) {
            None => None,
            Some(Value::Object(keys)) => Some(keys),
            Some(_) => return Err(refused()),
        };
        let mappings = match part(MAPPINGS) {
            None => None,
            Some(Value::String(mappings)) => Some(mappings),
            Some(_) => return Err(refused()),
        };
        Ok(Self {
            preferences: preferences.into_iter().collect(),
            keys,
            mappings,
        })
    }

    pub fn write(&self, file: &Path) -> io::Result<()> {
        let mut content = json!({
            "format": FORMAT,
            "version": VERSION,
            PREFERENCES: self.preferences,
        });
        if let Some(keys) = &self.keys {
            content[KEYS] = Value::Object(keys.clone());
        }
        if let Some(mappings) = &self.mappings {
            content[MAPPINGS] = mappings.as_str().into();
        }
        let text = format!("{content:#}\n");
        odist_pdf::replace(file, text.as_bytes(), || false).map(|_| ())
    }
}

impl ComputerSettings {
    pub fn exported(&self) -> PreferencesFile {
        let mut preferences = self.all();
        preferences.retain(|key, _| is_shared(key));
        PreferencesFile {
            preferences,
            keys: None,
            mappings: None,
        }
    }

    pub fn import(&self, file: &PreferencesFile) {
        let here = self.all();
        let shared = here.keys().filter(|key| is_shared(key));
        for key in shared.filter(|key| !file.preferences.contains_key(*key)) {
            self.remove(key);
        }
        for (key, value) in file.preferences.iter().filter(|(key, _)| is_shared(key)) {
            if here.get(key) != Some(value) {
                self.set(key, value.clone());
            }
        }
    }
}
