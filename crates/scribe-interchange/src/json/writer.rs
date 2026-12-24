use super::{FORMAT, JSON_VERSION};
use crate::asset::{Assets, assets_used_by};
use crate::base64;
use scribe_core::encoding::{annotation_value, node_value};
use scribe_core::{Annotation, Document, Id, Node};
use serde_json::Value;

const FIRST_MARKS: [&str; 7] = [
    "length",
    "font",
    "color",
    "highlight",
    "style",
    "link",
    "language",
];
const LINE_SEPARATORS: [(char, &str); 2] = [('\u{2028}', "\\u2028"), ('\u{2029}', "\\u2029")];

pub fn to_json(document: &Document, assets: &Assets) -> String {
    let mut file = Members::default();
    file.add("format", FORMAT.into());
    file.add("version", JSON_VERSION.into());
    file.add("id", document.id().to_string().into());
    file.add_lines("details", '{', details_of(document), '}');
    file.add_lines("assets", '{', assets_of(document, assets), '}');
    let annotations = document
        .annotations()
        .map(|record| annotation_json(record).in_one_line());
    file.add_lines("annotations", '[', annotations.collect(), ']');
    let nodes = in_document_order(document).map(|node| node_json(node).in_lines(2));
    file.add_lines("nodes", '[', nodes.collect(), ']');
    let json = file.in_lines(0) + "\n";
    LINE_SEPARATORS
        .iter()
        .fold(json, |json, (separator, escaped)| {
            if json.contains(*separator) {
                json.replace(*separator, escaped)
            } else {
                json
            }
        })
}

#[derive(Default)]
struct Members(Vec<String>);

impl Members {
    fn add(&mut self, name: &str, value: Value) {
        self.add_written(name, &value.to_string());
    }

    fn add_written(&mut self, name: &str, written: &str) {
        self.0.push(member(name, written));
    }

    fn add_lines(&mut self, name: &str, open: char, lines: Vec<String>, close: char) {
        self.add_lines_at(1, name, open, lines, close);
    }

    fn add_lines_at(
        &mut self,
        level: usize,
        name: &str,
        open: char,
        lines: Vec<String>,
        close: char,
    ) {
        if !lines.is_empty() {
            self.add_written(name, &block(level, open, &lines, close));
        }
    }

    fn in_one_line(&self) -> String {
        format!("{{{}}}", self.0.join(", "))
    }

    fn in_lines(&self, level: usize) -> String {
        block(level, '{', &self.0, '}')
    }
}

fn member(name: &str, written: &str) -> String {
    format!("{}: {written}", Value::from(name))
}

fn block(level: usize, open: char, lines: &[String], close: char) -> String {
    let outer = "  ".repeat(level);
    let separator = format!(",\n{outer}  ");
    format!(
        "{open}\n{outer}  {}\n{outer}{close}",
        lines.join(&separator)
    )
}

fn in_document_order(document: &Document) -> impl Iterator<Item = &Node> {
    let mut open: Vec<Id> = document.roots().iter().rev().copied().collect();
    std::iter::from_fn(move || {
        let node = document.node(open.pop()?)?;
        open.extend(node.children().iter().rev());
        Some(&**node)
    })
}

fn details_of(document: &Document) -> Vec<String> {
    let details = document.details().iter();
    details
        .map(|(name, value)| member(name, &value.to_string()))
        .collect()
}

fn assets_of(document: &Document, assets: &Assets) -> Vec<String> {
    let used = assets_used_by(document).into_iter();
    used.filter_map(|id| Some((id, assets.get(id)?)))
        .map(|(id, asset)| {
            let mut entry = Members::default();
            entry.add("type", asset.media_type.as_str().into());
            entry.add("data", base64::encode(&asset.bytes).into());
            member(id, &entry.in_one_line())
        })
        .collect()
}

fn node_json(node: &Node) -> Members {
    let mut entry = Members::default();
    for (name, value) in fields_of(node_value(node)) {
        match value {
            _ if name == "children" => {}
            Value::Array(runs) if name == "runs" => {
                let runs = runs.into_iter().map(marks_json);
                entry.add_lines_at(3, &name, '[', runs.collect(), ']');
            }
            value => entry.add(&name, value),
        }
    }
    entry
}

fn annotation_json(annotation: &Annotation) -> Members {
    let mut entry = Members::default();
    for (name, value) in fields_of(annotation_value(annotation)) {
        if name == "formerLook" {
            entry.add_written(&name, &marks_json(value));
        } else {
            entry.add(&name, value);
        }
    }
    entry
}

fn marks_json(marks: Value) -> String {
    let mut fields: Vec<(String, Value)> = fields_of(marks).collect();
    fields.sort_by_key(|(name, _)| {
        let place = FIRST_MARKS.iter().position(|first| first == name);
        place.unwrap_or(FIRST_MARKS.len())
    });
    let mut entry = Members::default();
    for (name, value) in fields {
        entry.add(&name, value);
    }
    entry.in_one_line()
}

fn fields_of(value: Value) -> impl Iterator<Item = (String, Value)> {
    let fields = match value {
        Value::Object(fields) => Some(fields),
        _ => None,
    };
    fields.into_iter().flatten()
}
