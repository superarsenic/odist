mod current;
mod fields;
mod legacy;
mod parts;
mod writer;

use crate::asset::{Asset, Assets};
use crate::budget::Budget;
use crate::{ImportError, base64};
use fields::Fields;
use sanat_core::Document;
use serde_json::Value;

pub use writer::to_json;

pub const JSON_VERSION: u64 = 100;
pub const MAX_JSON_BYTES: usize = 512 * 1024 * 1024;

const FORMAT: &str = "sanat-document";
const FORMER_FORMAT: &str = "scribe-document";
const NEWEST_LEGACY_VERSION: u64 = 18;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Import {
    pub document: Document,
    pub assets: Assets,
    pub names_its_document: bool,
}

pub fn from_json(json: &[u8]) -> Result<Import, ImportError> {
    from_json_within(json, &Budget::without_end())
}

pub(crate) fn from_json_within(json: &[u8], budget: &Budget) -> Result<Import, ImportError> {
    if json.len() > MAX_JSON_BYTES {
        return Err(ImportError::TooLarge);
    }
    let value: Value = serde_json::from_slice(json).map_err(|_| ImportError::NotJson)?;
    budget.check()?;
    let mut file = Fields::of(value).ok_or(ImportError::NotSanat)?;
    let format = file.take("format");
    let format = format.as_ref().and_then(Value::as_str);
    if !matches!(format, Some(FORMAT | FORMER_FORMAT)) {
        return Err(ImportError::NotSanat);
    }
    let version = file.take("version").as_ref().and_then(Value::as_u64);
    let assets = read_assets(file.take("assets"), budget)?;
    let document = match version {
        None | Some(0) => return Err(ImportError::MissingVersion),
        Some(1..=NEWEST_LEGACY_VERSION) => legacy::read(file, budget)?,
        Some(JSON_VERSION) => current::read(file, budget)?,
        Some(version) => return Err(ImportError::UnknownVersion(version)),
    };
    Ok(Import {
        document,
        assets,
        names_its_document: version == Some(JSON_VERSION),
    })
}

fn read_assets(assets: Option<Value>, budget: &Budget) -> Result<Assets, ImportError> {
    let entries = match assets {
        None => return Ok(Assets::new()),
        Some(Value::Object(entries)) => entries,
        Some(_) => return Err(ImportError::Asset),
    };
    let read = |(id, value): (String, Value)| {
        let media_type = value.get("type")?.as_str()?;
        let bytes = base64::decode(value.get("data")?.as_str()?)?;
        let asset = Asset::image(media_type, &bytes)?;
        (asset.id() == id).then_some((id, asset))
    };
    entries
        .into_iter()
        .map(|entry| {
            budget.check()?;
            read(entry).ok_or(ImportError::Asset)
        })
        .collect()
}
