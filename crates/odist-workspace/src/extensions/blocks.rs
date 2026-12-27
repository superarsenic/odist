use super::package::{ExtensionProblem, is_part, line, short_line};
use odist_core::StyleRef;
use odist_core::edit::{BlockField, BlockType, FieldContent};
use odist_core::style::BoxStyleRef;
use serde_json::{Map, Value};
use std::collections::HashSet;
use std::sync::Arc;

const BLOCKS: &str = "blocks";
const MOST_BLOCKS: usize = 100;
const MOST_FIELDS: usize = 100;
const MOST_VALUES: usize = 20;

type Entry = Map<String, Value>;

pub(super) fn blocks_of(
    manifest: &Entry,
    extension: &str,
) -> Result<Vec<BlockType>, ExtensionProblem> {
    let Some(blocks) = manifest.get(BLOCKS) else {
        return Ok(Vec::new());
    };
    let blocks = entries(Some(blocks), MOST_BLOCKS)?;
    let blocks: Vec<BlockType> = blocks
        .into_iter()
        .map(|block| block_type(block, extension))
        .collect::<Result<_, _>>()?;
    all_differ(blocks.iter().map(|block| &block.id))?;
    Ok(blocks)
}

fn block_type(block: &Entry, extension: &str) -> Result<BlockType, ExtensionProblem> {
    let fields: Vec<BlockField> = entries(block.get("fields"), MOST_FIELDS)?
        .into_iter()
        .map(field)
        .collect::<Result<_, _>>()?;
    all_differ(fields.iter().map(|field| &field.name))?;
    if fields.is_empty() {
        return Err(damaged());
    }
    Ok(BlockType {
        id: format!("{extension}/{}", part(block, "type")?).into(),
        name: line(block, "name").map_err(|_| damaged())?.into(),
        box_style: optional(block, "boxStyle", |name| {
            BoxStyleRef::from_name(name)
                .filter(|style| BoxStyleRef::BUILT_IN.contains(style))
                .map(|style| style.name().into())
        })?,
        fields,
    })
}

fn field(field: &Entry) -> Result<BlockField, ExtensionProblem> {
    let content = match field.get("kind").and_then(Value::as_str) {
        Some("text") => {
            let style = optional(field, "style", StyleRef::from_name)?;
            FieldContent::Text(style.unwrap_or_default())
        }
        Some("values") => FieldContent::Values(titles(field)?),
        _ => return Err(damaged()),
    };
    let title = optional(field, "title", |title| short_line(title).map(Arc::from))?;
    Ok(BlockField {
        name: part(field, "name")?.into(),
        title: title.unwrap_or_default(),
        content,
    })
}

fn titles(field: &Entry) -> Result<Vec<Arc<str>>, ExtensionProblem> {
    let titles = field.get("values").and_then(Value::as_array);
    let titles = titles.filter(|titles| (1..=MOST_VALUES).contains(&titles.len()));
    let titles = titles.ok_or_else(damaged)?.iter();
    titles
        .map(|title| title.as_str().and_then(short_line).map(Arc::from))
        .collect::<Option<_>>()
        .ok_or_else(damaged)
}

fn entries(list: Option<&Value>, most: usize) -> Result<Vec<&Entry>, ExtensionProblem> {
    let list = list.and_then(Value::as_array);
    let list = list.filter(|list| list.len() <= most).ok_or_else(damaged)?;
    let entries = list.iter().map(Value::as_object);
    entries.collect::<Option<_>>().ok_or_else(damaged)
}

fn optional<T>(
    entry: &Entry,
    name: &str,
    read: impl Fn(&str) -> Option<T>,
) -> Result<Option<T>, ExtensionProblem> {
    let Some(value) = entry.get(name) else {
        return Ok(None);
    };
    value.as_str().and_then(read).map(Some).ok_or_else(damaged)
}

fn part<'a>(entry: &'a Entry, name: &str) -> Result<&'a str, ExtensionProblem> {
    let part = entry.get(name).and_then(Value::as_str);
    part.filter(|part| is_part(part)).ok_or_else(damaged)
}

fn all_differ<'a>(names: impl Iterator<Item = &'a Arc<str>>) -> Result<(), ExtensionProblem> {
    let mut seen = HashSet::new();
    let mut names = names;
    names
        .all(|name| seen.insert(name))
        .then_some(())
        .ok_or_else(damaged)
}

fn damaged() -> ExtensionProblem {
    ExtensionProblem::Damaged(BLOCKS)
}
