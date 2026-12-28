use crate::StoreError;
use crate::reading::with_closed_file;
use rusqlite::{Connection, OptionalExtension};
use serde_json::Value;
use std::path::Path;

pub const CHAPTER_TYPE: &str = "chapterType";
const TEXT: &str = "text";
const LONGEST_NAME: usize = 40;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ChapterType {
    #[default]
    Text,
    Other(String),
}

impl ChapterType {
    fn named(value: &str) -> Self {
        let value = match serde_json::from_str(value) {
            Ok(Value::String(name)) => name,
            _ => value.to_owned(),
        };
        let letters = value.chars().filter(|letter| !letter.is_control());
        let name: String = letters.take(LONGEST_NAME).collect();
        match name.trim() {
            TEXT => Self::Text,
            name => Self::Other(name.to_owned()),
        }
    }

    pub(crate) fn in_file(connection: &Connection) -> Result<Self, StoreError> {
        let query = "SELECT value FROM settings WHERE key = ? ORDER BY scope LIMIT 1";
        let value: Option<String> = connection
            .query_row(query, [CHAPTER_TYPE], |row| row.get(0))
            .optional()?;
        Ok(value.map_or(Self::Text, |value| Self::named(&value)))
    }

    pub(crate) fn must_be_text(self) -> Result<(), StoreError> {
        match self {
            Self::Text => Ok(()),
            Self::Other(name) => Err(StoreError::OtherType(name)),
        }
    }
}

pub fn chapter_type(path: &Path) -> Result<ChapterType, StoreError> {
    with_closed_file(path, ChapterType::in_file)
}

pub(crate) fn refuse_other_types(path: &Path) -> Result<(), StoreError> {
    chapter_type(path).unwrap_or_default().must_be_text()
}
