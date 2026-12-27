use super::BoxStyleRef;
use super::family::numbered_until_free;
use crate::{Id, StyleRef};
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::sync::Arc;

pub const MOST_FIELDS: usize = 100;
pub const MOST_VALUES: usize = 20;
pub const LONGEST_BLOCK_NAME: usize = 100;

const LONGEST_NAME_PART: usize = 64;
const OWN_BLOCKS: &str = "user";
const TEXT: &str = "text";
const VALUES: &str = "values";
const NEW_FIELD: &str = "field";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockType {
    pub id: Arc<str>,
    pub name: Arc<str>,
    pub box_style: Option<BoxStyleRef>,
    pub fields: Vec<BlockField>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockField {
    pub name: Arc<str>,
    pub title: Arc<str>,
    pub content: FieldContent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldContent {
    Text(StyleRef),
    Values(Vec<Arc<str>>),
}

pub fn is_name_part(part: &str) -> bool {
    let is_letter_or_digit = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
    part.len() <= LONGEST_NAME_PART
        && part.bytes().next().is_some_and(is_letter_or_digit)
        && part
            .bytes()
            .all(|byte| is_letter_or_digit(byte) || byte == b'-')
}

pub fn short_line(text: &str) -> Option<&str> {
    let text = text.trim();
    let is_short = !text.is_empty() && text.chars().count() <= LONGEST_BLOCK_NAME;
    (is_short && !text.chars().any(char::is_control)).then_some(text)
}

impl BlockType {
    #[must_use]
    pub fn as_own(&self) -> Self {
        Self {
            id: format!("{OWN_BLOCKS}.{}/block", Id::generate()).into(),
            ..self.clone()
        }
    }

    pub fn free_field_name(&self) -> Arc<str> {
        let is_taken = |name: &str| self.fields.iter().any(|field| *field.name == *name);
        let numbers = 1..=self.fields.len() + 1;
        let mut names = numbers.map(|number| format!("{NEW_FIELD}-{number}"));
        names
            .find(|name| !is_taken(name))
            .unwrap_or_else(|| NEW_FIELD.to_owned())
            .into()
    }

    pub fn from_json(id: Arc<str>, block: &Value) -> Option<Self> {
        let fields = block["fields"].as_array()?;
        if !(1..=MOST_FIELDS).contains(&fields.len()) {
            return None;
        }
        let fields: Vec<_> = fields.iter().map(BlockField::from_json).collect();
        let fields = fields.into_iter().collect::<Option<Vec<_>>>()?;
        let mut names = HashSet::new();
        let all_differ = fields.iter().all(|field| names.insert(&*field.name));
        all_differ.then_some(())?;
        Some(Self {
            id,
            name: short_line(block["name"].as_str()?)?.into(),
            box_style: optional(&block["boxStyle"], BoxStyleRef::from_name)?,
            fields,
        })
    }

    pub fn to_json(&self) -> Value {
        let mut block = Map::new();
        block.insert("name".into(), (*self.name).into());
        if let Some(style) = self.box_style {
            block.insert("boxStyle".into(), style.name().into());
        }
        let fields = self.fields.iter().map(BlockField::to_json);
        block.insert("fields".into(), fields.collect());
        block.into()
    }
}

impl BlockField {
    fn from_json(field: &Value) -> Option<Self> {
        let content = match field["kind"].as_str()? {
            TEXT => {
                let style = optional(&field["style"], StyleRef::from_name)?;
                FieldContent::Text(style.unwrap_or_default())
            }
            VALUES => {
                let titles = field["values"].as_array()?;
                let titles = Some(titles).filter(|all| (1..=MOST_VALUES).contains(&all.len()))?;
                let titles = titles.iter().map(|title| short_line(title.as_str()?));
                FieldContent::Values(
                    titles
                        .map(|title| title.map(Arc::from))
                        .collect::<Option<_>>()?,
                )
            }
            _ => return None,
        };
        let name = field["name"].as_str().filter(|name| is_name_part(name))?;
        let title = optional(&field["title"], |title| short_line(title).map(Arc::from))?;
        Some(Self {
            name: name.into(),
            title: title.unwrap_or_default(),
            content,
        })
    }

    fn to_json(&self) -> Value {
        let mut field = json!({ "name": *self.name });
        if !self.title.is_empty() {
            field["title"] = (*self.title).into();
        }
        match &self.content {
            FieldContent::Text(style) => {
                field["kind"] = TEXT.into();
                if *style != StyleRef::default() {
                    field["style"] = style.name().into();
                }
            }
            FieldContent::Values(titles) => {
                field["kind"] = VALUES.into();
                field["values"] = titles.iter().map(|title| Value::from(&**title)).collect();
            }
        }
        field
    }
}

fn optional<T>(value: &Value, read: impl Fn(&str) -> Option<T>) -> Option<Option<T>> {
    match value {
        Value::Null => Some(None),
        Value::String(text) => read(text).map(Some),
        _ => None,
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BlockStyles(Vec<BlockType>);

impl BlockStyles {
    pub fn iter(&self) -> impl Iterator<Item = &BlockType> {
        self.0.iter()
    }

    pub fn get(&self, id: &str) -> Option<&BlockType> {
        self.0.iter().find(|block| *block.id == *id)
    }

    pub fn put(&mut self, block: BlockType) {
        let others = |name: &str| {
            let mut others = self.0.iter().filter(|other| other.id != block.id);
            others.any(|other| *other.name == *name)
        };
        let name = numbered_until_free(&block.name, others).into();
        let block = BlockType { name, ..block };
        match self.0.iter_mut().find(|known| known.id == block.id) {
            Some(known) => *known = block,
            None => self.0.push(block),
        }
        self.0
            .sort_by_cached_key(|block| (block.name.to_lowercase(), block.id.clone()));
    }

    pub fn remove(&mut self, id: &str) {
        self.0.retain(|block| *block.id != *id);
    }
}
