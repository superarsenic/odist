use super::builder::Builder;
use crate::{Document, Operation, Selection, Transaction};
use serde_json::Value;
use std::collections::BTreeMap;

const TITLE: &str = "title";
const AUTHOR: &str = "author";
const OWN_PREFIX: &str = "custom/";
const MOST_BYTES_IN_A_NAME: usize = 200;
const MOST_BYTES_IN_A_VALUE: usize = 10_000;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChapterDetails {
    pub title: String,
    pub author: String,
    pub own: Vec<OwnField>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OwnField {
    pub name: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum DetailsError {
    #[error("A field needs a name.")]
    NeedsName,
    #[error("Two fields are called “{0}”.")]
    NamedTwice(String),
    #[error("“{0}” is too long.")]
    TooLong(String),
}

impl ChapterDetails {
    pub fn of(document: &Document) -> Self {
        let text = |name| {
            let value = document.details().get(name).and_then(Value::as_str);
            value.unwrap_or_default().to_owned()
        };
        let own = document.details().iter().filter_map(|(name, value)| {
            Some(OwnField {
                name: name.strip_prefix(OWN_PREFIX)?.to_owned(),
                value: value.as_str()?.to_owned(),
            })
        });
        Self {
            title: text(TITLE),
            author: text(AUTHOR),
            own: own.collect(),
        }
    }

    fn values(&self) -> Result<BTreeMap<String, String>, DetailsError> {
        let mut values = BTreeMap::new();
        let mut add = |name: String, label: &str, value: String| {
            if value.is_empty() {
                return Ok(());
            }
            if name.len() > MOST_BYTES_IN_A_NAME || value.len() > MOST_BYTES_IN_A_VALUE {
                return Err(DetailsError::TooLong(label.to_owned()));
            }
            match values.insert(name, value) {
                Some(_) => Err(DetailsError::NamedTwice(label.to_owned())),
                None => Ok(()),
            }
        };
        add(TITLE.to_owned(), "Title", tidied(&self.title))?;
        add(AUTHOR.to_owned(), "Author", tidied(&self.author))?;
        for field in &self.own {
            let (name, value) = (tidied(&field.name), tidied(&field.value));
            if name.is_empty() && !value.is_empty() {
                return Err(DetailsError::NeedsName);
            }
            add(format!("{OWN_PREFIX}{name}"), &name, value)?;
        }
        Ok(values)
    }
}

pub fn set_details(
    document: &Document,
    selection: Selection,
    wanted: &ChapterDetails,
) -> Result<Transaction, DetailsError> {
    let values = wanted.values()?;
    let before = document.details();
    let lost = before
        .iter()
        .filter(|(name, value)| is_shown(name, value) && !values.contains_key(*name))
        .map(|(name, value)| Operation::SetDetail {
            name: name.into(),
            from: Some(value.clone()),
            to: None,
        });
    let mut operations: Vec<Operation> = lost.collect();
    for (name, value) in values {
        let from = before.get(&name).cloned();
        let to = Some(Value::from(value));
        if from != to {
            operations.push(Operation::SetDetail {
                name: name.as_str().into(),
                from,
                to,
            });
        }
    }
    let mut builder = Builder::new(document, selection);
    builder.push_all(operations);
    Ok(builder.finish_keeping_selection())
}

fn is_shown(name: &str, value: &Value) -> bool {
    value.is_string() && (name == TITLE || name == AUTHOR || name.starts_with(OWN_PREFIX))
}

fn tidied(text: &str) -> String {
    let is_between_words = |letter: char| letter.is_whitespace() || letter.is_control();
    let words = text.split(is_between_words).filter(|word| !word.is_empty());
    words.collect::<Vec<_>>().join(" ")
}
