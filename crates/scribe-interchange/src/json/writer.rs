use super::names::role_name;
use super::{FORMAT, JSON_VERSION};
use crate::asset::{Assets, assets_used_by};
use crate::base64;
use scribe_core::style::LOOK_NAMES;
use scribe_core::{
    Annotation, AnnotationSet, Attributes, Document, Id, MarkRun, Marks, Node, StyleRef,
};
use serde_json::{Map, Value, json};

const TENTHS: f64 = 10.0;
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
    entry.add("id", node.id.to_string().into());
    entry.add("kind", node.kind.name().into());
    if let Some(parent) = node.parent {
        entry.add("parent", parent.to_string().into());
    }
    if node.style != StyleRef::default() {
        entry.add("style", node.style.name().into());
    }
    add_attributes(&mut entry, "attributes", &node.attributes);
    add_attributes(&mut entry, "meta", &node.meta);
    add_annotations(&mut entry, &node.annotations);
    if let Some(text) = node.text() {
        entry.add("text", text.as_str().into());
        if text.runs().iter().any(|run| run.marks != Marks::default()) {
            let runs = text.runs().iter().map(|run| run_json(run).in_one_line());
            entry.add_lines_at(3, "runs", '[', runs.collect(), ']');
        }
    }
    entry
}

fn add_attributes(entry: &mut Members, name: &str, attributes: &Attributes) {
    if !attributes.is_empty() {
        let values = attributes.iter();
        let object: Map<String, Value> = values
            .map(|(name, value)| (name.to_owned(), value.clone()))
            .collect();
        entry.add(name, object.into());
    }
}

fn add_annotations(entry: &mut Members, annotations: &AnnotationSet) {
    if !annotations.is_empty() {
        let marks = annotations.iter();
        let names = marks.map(|mark| format!("{}:{}", role_name(mark.role), mark.annotation));
        entry.add("annotations", names.collect());
    }
}

fn run_json(run: &MarkRun) -> Members {
    let mut entry = Members::default();
    entry.add("length", run.length.into());
    add_marks(&mut entry, &run.marks);
    entry
}

fn add_marks(entry: &mut Members, marks: &Marks) {
    let mut add_text = |name: &str, value: Option<String>| {
        if let Some(value) = value {
            entry.add(name, value.into());
        }
    };
    add_text("font", marks.font.as_deref().map(str::to_owned));
    add_text("color", marks.color.map(|color| color.text().into_owned()));
    add_text(
        "highlight",
        marks.highlight.map(|color| color.text().into_owned()),
    );
    add_text("style", marks.style.map(|style| style.name().into_owned()));
    add_text("link", marks.link.as_deref().map(str::to_owned));
    add_text("language", marks.language.as_deref().map(str::to_owned));
    let looks = LOOK_NAMES
        .iter()
        .filter(|(look, _)| marks.look.contains(*look));
    if !marks.look.is_empty() {
        entry.add("marks", looks.map(|(_, name)| *name).collect());
    }
    if let Some(tenths) = marks.size_tenths {
        entry.add("size", size_json(tenths));
    }
    if let Some(object) = &marks.object {
        let mut written = json!({ "type": &*object.kind });
        if !object.data.is_null() {
            written["data"] = object.data.clone();
        }
        entry.add("object", written);
    }
    add_annotations(entry, &marks.annotations);
}

fn size_json(tenths: u16) -> Value {
    if tenths.is_multiple_of(10) {
        (tenths / 10).into()
    } else {
        (f64::from(tenths) / TENTHS).into()
    }
}

fn annotation_json(annotation: &Annotation) -> Members {
    let mut entry = Members::default();
    entry.add("id", annotation.id.to_string().into());
    entry.add("kind", (*annotation.kind).into());
    entry.add("author", annotation.author.to_string().into());
    entry.add("created", annotation.created_ms.into());
    if let Some(parent) = annotation.parent {
        entry.add("parent", parent.to_string().into());
    }
    if !annotation.text.is_empty() {
        entry.add("text", (*annotation.text).into());
    }
    if let Some(look) = &annotation.former_look {
        let mut marks = Members::default();
        add_marks(&mut marks, look);
        entry.add_written("formerLook", &marks.in_one_line());
    }
    if !annotation.data.is_null() {
        entry.add("data", annotation.data.clone());
    }
    entry
}
