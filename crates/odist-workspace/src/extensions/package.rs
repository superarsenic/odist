use super::blocks::blocks_of;
use super::included::INCLUDED_EXTENSIONS;
use odist_core::style::{BlockType, is_name_part, short_line};
use serde_json::{Map, Value};
use std::io;
use thiserror::Error;

pub const EXTENSION_ENDING: &str = "odist-extension";
pub const MAX_EXTENSION_BYTES: usize = 16 * 1024 * 1024;

const FORMAT: &str = "odist-extension";
const WITHOUT_CODE: u64 = 1;
const FORMAT_VERSION: u64 = 2;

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
    pub code: Option<String>,
}

impl ExtensionPackage {
    pub fn read(bytes: &[u8]) -> Result<Self, ExtensionProblem> {
        let package = Self::parse(bytes)?;
        let mut included = INCLUDED_EXTENSIONS.iter();
        match included.find(|known| known.id == package.id) {
            Some(known) => Err(ExtensionProblem::Included(known.name)),
            None => Ok(package),
        }
    }

    pub(super) fn parse(bytes: &[u8]) -> Result<Self, ExtensionProblem> {
        if bytes.len() > MAX_EXTENSION_BYTES {
            return Err(ExtensionProblem::TooLarge);
        }
        let Ok(Value::Object(manifest)) = serde_json::from_slice(bytes) else {
            return Err(ExtensionProblem::NotAnExtension);
        };
        if manifest.get("format").and_then(Value::as_str) != Some(FORMAT) {
            return Err(ExtensionProblem::NotAnExtension);
        }
        let version = manifest.get("formatVersion").and_then(Value::as_u64);
        match version {
            Some(WITHOUT_CODE..=FORMAT_VERSION) => {}
            Some(version) if version > FORMAT_VERSION => return Err(ExtensionProblem::NewerFormat),
            _ => return Err(ExtensionProblem::Damaged("formatVersion")),
        }
        let id = line(&manifest, "id")?;
        if !is_extension_id(&id) {
            return Err(ExtensionProblem::Damaged("id"));
        }
        let code = match manifest.get("code") {
            None => None,
            Some(_) if version == Some(WITHOUT_CODE) => {
                return Err(ExtensionProblem::Damaged("formatVersion"));
            }
            Some(Value::String(code)) => Some(code.clone()),
            Some(_) => return Err(ExtensionProblem::Damaged("code")),
        };
        Ok(Self {
            code,
            blocks: blocks_of(&manifest, &id)?,
            id,
            name: line(&manifest, "name")?,
            version: line(&manifest, "version")?,
            author: line(&manifest, "author")?,
            licence: line(&manifest, "licence")?,
        })
    }
}

fn line(manifest: &Map<String, Value>, field: &'static str) -> Result<String, ExtensionProblem> {
    let text = manifest.get(field).and_then(Value::as_str);
    text.and_then(short_line)
        .map(str::to_owned)
        .ok_or(ExtensionProblem::Damaged(field))
}

pub(super) fn is_extension_id(id: &str) -> bool {
    let mut parts = id.split('.');
    let has_two = [parts.next(), parts.next()]
        .into_iter()
        .all(|part| part.is_some_and(is_name_part));
    has_two && parts.next().is_none()
}
