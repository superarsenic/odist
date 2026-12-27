use super::blocks::blocks_of;
use super::included::INCLUDED_EXTENSIONS;
use odist_core::edit::BlockType;
use serde_json::{Map, Value};
use std::io;
use thiserror::Error;

pub const EXTENSION_ENDING: &str = "odist-extension";
pub const MAX_EXTENSION_BYTES: usize = 16 * 1024 * 1024;

const FORMAT: &str = "odist-extension";
const FORMAT_VERSION: u64 = 1;
const LONGEST_PART: usize = 64;
const LONGEST_NAME: usize = 100;

#[derive(Debug, Error)]
pub enum ExtensionProblem {
    #[error("This is not an extension for Odist.")]
    NotAnExtension,
    #[error("It needs a newer version of Odist.")]
    NewerFormat,
    #[error("The extension is damaged: “{0}” is missing or wrong.")]
    Damaged(&'static str),
    #[error("The file is too large for an extension.")]
    TooLarge,
    #[error("{0} comes with Odist already.")]
    Included(&'static str),
    #[error("The file cannot be used: {0}")]
    File(#[from] io::Error),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtensionPackage {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub licence: String,
    pub blocks: Vec<BlockType>,
}

impl ExtensionPackage {
    pub fn read(bytes: &[u8]) -> Result<Self, ExtensionProblem> {
        if bytes.len() > MAX_EXTENSION_BYTES {
            return Err(ExtensionProblem::TooLarge);
        }
        let Ok(Value::Object(manifest)) = serde_json::from_slice(bytes) else {
            return Err(ExtensionProblem::NotAnExtension);
        };
        if manifest.get("format").and_then(Value::as_str) != Some(FORMAT) {
            return Err(ExtensionProblem::NotAnExtension);
        }
        match manifest.get("formatVersion").and_then(Value::as_u64) {
            Some(FORMAT_VERSION) => {}
            Some(version) if version > FORMAT_VERSION => return Err(ExtensionProblem::NewerFormat),
            _ => return Err(ExtensionProblem::Damaged("formatVersion")),
        }
        let id = line(&manifest, "id")?;
        if !is_extension_id(&id) {
            return Err(ExtensionProblem::Damaged("id"));
        }
        let mut included = INCLUDED_EXTENSIONS.iter();
        if let Some(known) = included.find(|known| known.id == id) {
            return Err(ExtensionProblem::Included(known.name));
        }
        Ok(Self {
            blocks: blocks_of(&manifest, &id)?,
            id,
            name: line(&manifest, "name")?,
            version: line(&manifest, "version")?,
            author: line(&manifest, "author")?,
            licence: line(&manifest, "licence")?,
        })
    }
}

pub(super) fn line(
    manifest: &Map<String, Value>,
    field: &'static str,
) -> Result<String, ExtensionProblem> {
    let text = manifest.get(field).and_then(Value::as_str);
    text.and_then(short_line)
        .map(str::to_owned)
        .ok_or(ExtensionProblem::Damaged(field))
}

pub(super) fn short_line(text: &str) -> Option<&str> {
    let text = text.trim();
    let is_short = !text.is_empty() && text.chars().count() <= LONGEST_NAME;
    (is_short && !text.chars().any(char::is_control)).then_some(text)
}

pub(super) fn is_extension_id(id: &str) -> bool {
    let mut parts = id.split('.');
    let has_two = [parts.next(), parts.next()]
        .into_iter()
        .all(|part| part.is_some_and(is_part));
    has_two && parts.next().is_none()
}

pub(super) fn is_part(part: &str) -> bool {
    part.len() <= LONGEST_PART
        && !part.is_empty()
        && !part.starts_with('-')
        && part
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}
