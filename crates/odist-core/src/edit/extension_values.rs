use super::builder::Builder;
use crate::{Document, Selection, Transaction};
use serde_json::Value;
use std::collections::BTreeMap;

const PREFIX: &str = "extension/";

pub fn is_extension_value(name: &str) -> bool {
    name.starts_with(PREFIX)
}

pub fn extension_value_name(extension: &str, key: &str) -> String {
    format!("{PREFIX}{extension}/{key}")
}

pub fn extension_values(document: &Document, extension: &str) -> BTreeMap<String, Value> {
    let start = extension_value_name(extension, "");
    let details = document.details().iter();
    let own = details.filter_map(|(name, value)| Some((name.strip_prefix(&*start)?, value)));
    own.map(|(key, value)| (key.to_owned(), value.clone()))
        .collect()
}

pub fn set_extension_values(
    document: &Document,
    selection: Selection,
    extension: &str,
    values: &[(String, Option<Value>)],
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    for (key, value) in values {
        builder.set_detail(&extension_value_name(extension, key), value.clone());
    }
    builder.finish_keeping_selection()
}
