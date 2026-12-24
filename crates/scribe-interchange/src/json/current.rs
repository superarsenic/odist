use super::fields::{Fields, Read};
use super::marks::{read_marks, read_text};
use crate::ImportError;
use scribe_core::{Annotation, Content, Document, DocumentParts, Id, Node, NodeKind, StyleRef};
use serde_json::Value;
use std::collections::HashSet;
use std::sync::Arc;

const NODES: ImportError = ImportError::DamagedPart("the list of nodes");
const ANNOTATIONS: ImportError = ImportError::DamagedPart("the list of annotations");

pub fn read(mut file: Fields) -> Result<Document, ImportError> {
    let id = file
        .id("id", "")
        .map_err(|_| ImportError::DamagedPart("the id"))?;
    let id = id.ok_or(ImportError::DamagedPart("the id"))?;
    let details = file.attributes("details", "");
    let details = details.map_err(|_| ImportError::DamagedPart("the list of details"))?;
    let nodes = file.list("nodes", "").map_err(|_| NODES)?.ok_or(NODES)?;
    let annotations = file.list("annotations", "").map_err(|_| ANNOTATIONS)?;
    file.end()
        .map_err(|_| ImportError::DamagedPart("a field that this build does not know"))?;
    let nodes: Result<Vec<Node>, ImportError> = numbered(nodes, read_node, |number, problem| {
        ImportError::Block { number, problem }
    });
    let annotations = numbered(
        annotations.unwrap_or_default(),
        read_annotation,
        |number, problem| ImportError::Annotation { number, problem },
    );
    let parts = DocumentParts {
        annotations: annotations?,
        details,
        ..DocumentParts::in_order(id, with_containers(nodes?))
    };
    Ok(Document::from_parts(parts)?)
}

pub fn numbered<T>(
    values: Vec<Value>,
    read: impl Fn(Value) -> Read<T>,
    error: impl Fn(usize, &'static str) -> ImportError,
) -> Result<Vec<T>, ImportError> {
    let numbered = values.into_iter().zip(1..);
    numbered
        .map(|(value, number)| read(value).map_err(|problem| error(number, problem)))
        .collect()
}

fn read_node(value: Value) -> Read<Node> {
    let mut fields = Fields::of(value).ok_or("it is not an object")?;
    let id = fields.id("id", "its id cannot be read")?;
    let kind = fields.text("kind", "its kind cannot be read")?;
    let kind = kind.ok_or("its kind is missing")?;
    let runs = fields.list("runs", "its formatting cannot be read")?;
    let content = match fields.text("text", "its text cannot be read")? {
        Some(text) => Content::Text(read_text(&text, runs, read_marks)?),
        None if runs.is_some() => return Err("it has formatting but no text"),
        None => Content::Leaf,
    };
    let style = fields.named("style", StyleRef::from_name, "its style is unknown")?;
    let node = Node {
        id: id.ok_or("its id is missing")?,
        parent: fields.id("parent", "its parent cannot be read")?,
        kind: NodeKind::from_name(&kind),
        style: style.unwrap_or_default(),
        attributes: fields.attributes("attributes", "its attributes cannot be read")?,
        meta: fields.attributes("meta", "its metadata cannot be read")?,
        annotations: fields.annotations()?,
        content,
    };
    fields.end()?;
    Ok(node)
}

fn with_containers(mut nodes: Vec<Node>) -> Vec<Node> {
    let parents: HashSet<Id> = nodes.iter().filter_map(|node| node.parent).collect();
    for node in &mut nodes {
        if node.content == Content::Leaf && parents.contains(&node.id) {
            node.content = Content::Children(Arc::default());
        }
    }
    nodes
}

fn read_annotation(value: Value) -> Read<Annotation> {
    let mut fields = Fields::of(value).ok_or("it is not an object")?;
    let annotation = annotation_from(&mut fields, |look| {
        let mut look = Fields::of(look).ok_or("its former look cannot be read")?;
        let marks = read_marks(&mut look)?;
        look.end()?;
        Ok(marks)
    })?;
    fields.end()?;
    Ok(annotation)
}

pub fn annotation_from(
    fields: &mut Fields,
    read_look: impl Fn(Value) -> Read<scribe_core::Marks>,
) -> Read<Annotation> {
    let id = fields.id("id", "its id cannot be read")?;
    let author = fields.id("author", "its author cannot be read")?;
    let kind = fields.text("kind", "its kind cannot be read")?;
    let created = fields.take("created").as_ref().and_then(Value::as_i64);
    let text = fields.text("text", "its text cannot be read")?;
    let look = fields.take("formerLook").map(read_look).transpose()?;
    Ok(Annotation {
        id: id.ok_or("its id is missing")?,
        kind: kind.ok_or("its kind is missing")?.into(),
        author: author.ok_or("its author is missing")?,
        created_ms: created.ok_or("its time cannot be read")?,
        parent: fields.id("parent", "its parent cannot be read")?,
        text: text.unwrap_or_default().into(),
        former_look: look.map(Arc::new),
        data: fields.take("data").unwrap_or_default(),
    })
}
