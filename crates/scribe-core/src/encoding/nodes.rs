use super::fields::{Reader, Writer};
use super::marks::{
    annotations_from, annotations_value, marks_from, marks_value, runs_value, text_from,
};
use super::{Read, Unreadable};
use crate::{Annotation, Content, Node, NodeKind, StyleRef, Text};
use serde_json::Value;
use std::sync::Arc;

const NODE: &str = "a paragraph or container";
const ANNOTATION: &str = "an annotation";
const TEXT: &str = "a text";

impl Writer {
    pub(super) fn with_text(self, text: &Text) -> Self {
        self.with("text", text.as_str())
            .with_some("runs", runs_value(text.runs()))
    }
}

impl Reader {
    pub(super) fn some_text(&mut self) -> Read<Option<Text>> {
        let runs = self.take("runs");
        match self.text("text")? {
            Some(content) => text_from(&content, runs).map(Some),
            None if runs.is_some() => Err(Unreadable(TEXT)),
            None => Ok(None),
        }
    }
}

pub fn node_value(node: &Node) -> Value {
    let writer = Writer::default()
        .with_id("id", node.id)
        .with("kind", node.kind.name())
        .with_some("parent", node.parent.map(|parent| parent.to_string()))
        .with_some(
            "style",
            (node.style != StyleRef::default()).then(|| node.style.name()),
        )
        .with_attributes("attributes", &node.attributes)
        .with_attributes("meta", &node.meta)
        .with_some("annotations", annotations_value(&node.annotations));
    match &node.content {
        Content::Text(text) => writer.with_text(text),
        Content::Children(children) => {
            let children = children.iter().map(|child| Value::from(child.to_string()));
            writer.with("children", children.collect::<Value>())
        }
        Content::Leaf => writer,
    }
    .finish()
}

pub fn node_from(value: Value) -> Read<Node> {
    let mut reader = Reader::of(value, NODE)?;
    let text = reader.some_text()?;
    let children = reader.some("children", |children| {
        let children = children.as_array()?.iter();
        children
            .map(|child| crate::Id::parse(child.as_str()?))
            .collect::<Option<Arc<[_]>>>()
    })?;
    let content = match (text, children) {
        (Some(_), Some(_)) => return Err(Unreadable(NODE)),
        (Some(text), None) => Content::Text(text),
        (None, Some(children)) => Content::Children(children),
        (None, None) => Content::Leaf,
    };
    let node = Node {
        id: reader.id("id")?,
        parent: reader.some_id("parent")?,
        kind: reader.one("kind", |kind| kind.as_str().map(NodeKind::from_name))?,
        style: reader
            .named("style", StyleRef::from_name)?
            .unwrap_or_default(),
        attributes: reader.attributes("attributes")?,
        meta: reader.attributes("meta")?,
        annotations: annotations_from(reader.take("annotations"))?,
        content,
    };
    reader.end()?;
    Ok(node)
}

pub fn annotation_value(annotation: &Annotation) -> Value {
    let look = annotation.former_look.as_deref().map(marks_value);
    let data = Some(&annotation.data).filter(|data| !data.is_null());
    Writer::default()
        .with_id("id", annotation.id)
        .with("kind", &*annotation.kind)
        .with_id("author", annotation.author)
        .with("created", annotation.created_ms)
        .with_some("parent", annotation.parent.map(|parent| parent.to_string()))
        .with_some(
            "text",
            Some(&*annotation.text).filter(|text| !text.is_empty()),
        )
        .with_some("formerLook", look)
        .with_some("data", data.cloned())
        .finish()
}

pub fn annotation_from(value: Value) -> Read<Annotation> {
    let mut reader = Reader::of(value, ANNOTATION)?;
    let annotation = Annotation {
        id: reader.id("id")?,
        kind: reader.one("kind", |kind| kind.as_str().map(Arc::from))?,
        author: reader.id("author")?,
        created_ms: reader.one("created", Value::as_i64)?,
        parent: reader.some_id("parent")?,
        text: reader.text("text")?.unwrap_or_default().into(),
        former_look: reader
            .take("formerLook")
            .map(|look| marks_from(look).map(Arc::new))
            .transpose()?,
        data: reader.take("data").unwrap_or_default(),
    };
    reader.end()?;
    Ok(annotation)
}
