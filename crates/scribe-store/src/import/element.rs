use super::marks::read_runs;
use super::{LeftOut, row::FormerRow};
use scribe_core::{Id, OBJECT_CHARACTER};
use scribe_interchange::from_json;
use serde_json::{Map, Value, json};
use std::collections::HashMap;

pub(super) const FORMAT: &str = "scribe-document";
pub(super) const JSON_VERSION: u64 = 18;

const BODY: &str = "Body";
const LIST: &str = "list";
const LIST_FIELDS: [&str; 4] = ["kind", "level", "checked", "start"];
const SPACING: &str = "format";
const SPACING_FIELDS: [&str; 8] = [
    "spaceBefore",
    "spaceAfter",
    "indentStart",
    "indentEnd",
    "firstLineIndent",
    "lineSpacing",
    "lineSpacingMode",
    "keepWithNext",
];
const NAMED_FIELDS: [&str; 3] = ["alignment", "columns", "break"];
const FORMER_ATTRIBUTES: &str = "former.attributes";
const UNREADABLE: char = char::REPLACEMENT_CHARACTER;

#[derive(Default)]
pub(super) struct Elements {
    known: HashMap<String, bool>,
    pub(super) left_out: Vec<LeftOut>,
}

pub(super) fn is_readable(parts: Value) -> bool {
    let mut file = json!({
        "format": FORMAT,
        "version": JSON_VERSION,
        "blocks": [{ "id": Id::NIL.to_string(), "style": BODY, "text": "" }],
    });
    let (Some(file), Value::Object(parts)) = (file.as_object_mut(), parts) else {
        return false;
    };
    file.extend(parts);
    serde_json::to_vec(&file).is_ok_and(|json| from_json(&json).is_ok())
}

fn paragraph(fields: Value) -> Value {
    let mut paragraph = json!({ "id": Id::NIL.to_string(), "style": BODY, "text": "" });
    if let (Some(paragraph), Value::Object(fields)) = (paragraph.as_object_mut(), fields) {
        paragraph.extend(fields);
    }
    json!({ "blocks": [paragraph] })
}

fn split(value: &Value, known: &[&str]) -> Option<(Map<String, Value>, Map<String, Value>)> {
    let entries = value.as_object()?.clone().into_iter();
    Some(entries.partition(|(name, _)| known.contains(&&**name)))
}

fn as_list(mut fields: Map<String, Value>) -> Option<Value> {
    if fields.get("kind")? == "none" {
        return None;
    }
    if let Some(checked) = fields.get_mut("checked") {
        *checked = (*checked == true || checked.as_u64().is_some_and(|number| number != 0)).into();
    }
    Some(fields.into())
}

fn as_spacing(fields: Map<String, Value>) -> Option<Value> {
    (!fields.is_empty()).then(|| fields.into())
}

impl Elements {
    fn accepts(&mut self, name: &str, value: &Value) -> bool {
        let fields = json!({ name: value });
        let known = self.known.entry(fields.to_string());
        *known.or_insert_with(|| is_readable(paragraph(fields)))
    }

    fn attributes_of(&mut self, row: &FormerRow, number: usize) -> Preserved {
        let mut read = |stored: &Option<Option<Value>>, part| match stored {
            None => Value::Null,
            Some(Some(value)) => value.clone(),
            Some(None) => {
                self.left_out.push(LeftOut::Attributes { number, part });
                Value::Null
            }
        };
        Preserved {
            attributes: read(&row.attributes, "attributes"),
            overrides: read(&row.overrides, "formatting"),
            meta: read(&row.meta, "additional data"),
        }
    }

    pub(super) fn block(&mut self, row: &FormerRow, is_custom: bool, number: usize) -> Value {
        let mut kept = self.attributes_of(row, number);
        let mut block = Map::new();
        let style = match &row.style {
            Some(style) if self.accepts("style", &json!(style)) => &**style,
            _ => BODY,
        };
        let is_kept_as_it_is = |stored: &String| stored != style || (is_custom && stored == BODY);
        let other_style = row.style.clone().filter(is_kept_as_it_is);
        block.insert("style".to_owned(), style.into());
        if is_custom {
            block.insert("type".to_owned(), row.kind.clone().into());
        }
        if let Value::Object(overrides) = &mut kept.overrides {
            self.take_known(overrides, &mut block);
        }
        kept.write(other_style, &mut block);
        self.add_text(row, number, &mut block);
        row.write_place(&mut block);
        block.into()
    }

    pub(super) fn container(&mut self, row: &FormerRow, number: usize) -> Value {
        let mut container = Map::new();
        container.insert("type".to_owned(), row.kind.clone().into());
        let kept = self.attributes_of(row, number);
        kept.write(row.style.clone(), &mut container);
        row.write_place(&mut container);
        container.into()
    }

    fn take_known(&mut self, overrides: &mut Map<String, Value>, block: &mut Map<String, Value>) {
        for name in NAMED_FIELDS {
            let value = overrides.get(name).cloned();
            let value = value.filter(|value| *value != 0 && self.accepts(name, value));
            if let Some(value) = value {
                block.insert(name.to_owned(), value);
                overrides.shift_remove(name);
            }
        }
        type Written = fn(Map<String, Value>) -> Option<Value>;
        let grouped: [(&str, &[&str], Written); 2] = [
            (LIST, &LIST_FIELDS, as_list),
            (SPACING, &SPACING_FIELDS, as_spacing),
        ];
        for (name, fields, written) in grouped {
            let parts = overrides.get(name).and_then(|value| split(value, fields));
            let Some((known, rest)) = parts else {
                continue;
            };
            let Some(value) = written(known).filter(|value| self.accepts(name, value)) else {
                continue;
            };
            block.insert(name.to_owned(), value);
            if rest.is_empty() {
                overrides.shift_remove(name);
            } else {
                overrides.insert(name.to_owned(), rest.into());
            }
        }
    }

    fn add_text(&mut self, row: &FormerRow, number: usize, block: &mut Map<String, Value>) {
        let text = String::from_utf8_lossy(&row.text);
        if text.as_bytes() != row.text {
            self.left_out.push(LeftOut::Characters(number));
        }
        let runs = match &row.marks {
            Some(marks) => read_runs(marks),
            None => Some(Vec::new()),
        };
        let has_no_objects = !text.contains(OBJECT_CHARACTER);
        let has_no_marks = runs.as_ref().is_some_and(Vec::is_empty);
        if has_no_marks && has_no_objects {
            block.insert("text".to_owned(), text.into());
            return;
        }
        let runs = runs.filter(|runs| {
            let fields = json!({ "text": text, "runs": runs });
            !runs.is_empty() && is_readable(paragraph(fields))
        });
        if let Some(runs) = runs {
            block.insert("runs".to_owned(), runs.into());
            block.insert("text".to_owned(), text.into());
        } else {
            self.left_out.push(LeftOut::Formatting(number));
            let text = text.replace(OBJECT_CHARACTER, &UNREADABLE.to_string());
            block.insert("text".to_owned(), text.into());
        }
    }
}

struct Preserved {
    attributes: Value,
    overrides: Value,
    meta: Value,
}

impl Preserved {
    fn write(mut self, style: Option<String>, element: &mut Map<String, Value>) {
        if self.attributes.is_object() {
            element.insert("attributes".to_owned(), self.attributes);
        } else if !self.attributes.is_null() {
            if !self.meta.is_object() {
                self.meta = json!({});
            }
            self.meta[FORMER_ATTRIBUTES] = self.attributes;
        }
        let mut preserved = Map::new();
        let sections = [("overrides", self.overrides), ("meta", self.meta)];
        for (name, value) in sections {
            if !value.is_null() && value != json!({}) {
                preserved.insert(name.to_owned(), value);
            }
        }
        if let Some(style) = style {
            preserved.insert("style".to_owned(), style.into());
        }
        if !preserved.is_empty() {
            element.insert("preserved".to_owned(), preserved.into());
        }
    }
}
