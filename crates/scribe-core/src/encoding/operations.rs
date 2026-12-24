use super::fields::{Reader, Writer};
use super::marks::{annotations_from, annotations_value, runs_from, runs_value};
use super::nodes::{annotation_from, annotation_value, node_from, node_value};
use super::{Read, Unreadable};
use crate::{CharOffset, Id, MarkRun, Operation, StyleRef};
use serde_json::Value;
use std::sync::Arc;

const OPERATION: &str = "a change";

pub fn operations_value(operations: &[Operation]) -> Value {
    operations.iter().map(operation_value).collect()
}

pub fn operations_from(value: Value) -> Read<Vec<Operation>> {
    let Value::Array(operations) = value else {
        return Err(Unreadable(OPERATION));
    };
    operations.into_iter().map(operation_from).collect()
}

fn named(name: &str) -> Writer {
    Writer::default().with("type", name)
}

fn all_runs(runs: &[MarkRun]) -> Value {
    runs_value(runs).unwrap_or_else(|| {
        let plain = runs.iter();
        plain
            .map(|run| Writer::default().with("length", run.length).finish())
            .collect()
    })
}

fn id_or_null(id: Option<Id>) -> Value {
    id.map(|id| id.to_string()).into()
}

fn operation_value(operation: &Operation) -> Value {
    let of_text = |name, node: &Id, offset: &CharOffset| {
        named(name).with_id("node", *node).with("offset", offset.0)
    };
    match operation {
        Operation::InsertText { node, offset, text } => {
            of_text("insertText", node, offset).with_text(text)
        }
        Operation::DeleteText { node, offset, text } => {
            of_text("deleteText", node, offset).with_text(text)
        }
        Operation::FormatText {
            node,
            offset,
            from,
            to,
        } => of_text("formatText", node, offset)
            .with("from", all_runs(from))
            .with("to", all_runs(to)),
        Operation::InsertNode { after, node } => named("insertNode")
            .with("after", id_or_null(*after))
            .with("node", node_value(node)),
        Operation::RemoveNode { after, node } => named("removeNode")
            .with("after", id_or_null(*after))
            .with("node", node_value(node)),
        Operation::MoveNode {
            node,
            from_parent,
            from_after,
            to_parent,
            to_after,
        } => named("moveNode")
            .with_id("node", *node)
            .with("fromParent", id_or_null(*from_parent))
            .with("fromAfter", id_or_null(*from_after))
            .with("toParent", id_or_null(*to_parent))
            .with("toAfter", id_or_null(*to_after)),
        Operation::SetStyle { node, from, to } => named("setStyle")
            .with_id("node", *node)
            .with("from", from.name())
            .with("to", to.name()),
        Operation::SetAttribute {
            node,
            name,
            from,
            to,
        } => named("setAttribute")
            .with_id("node", *node)
            .with("name", &**name)
            .with_some("from", from.clone())
            .with_some("to", to.clone()),
        Operation::SetDetail { name, from, to } => named("setDetail")
            .with("name", &**name)
            .with_some("from", from.clone())
            .with_some("to", to.clone()),
        Operation::SetNodeAnnotations { node, from, to } => named("setNodeAnnotations")
            .with_id("node", *node)
            .with_some("from", annotations_value(from))
            .with_some("to", annotations_value(to)),
        Operation::InsertAnnotation(annotation) => {
            named("insertAnnotation").with("annotation", annotation_value(annotation))
        }
        Operation::RemoveAnnotation(annotation) => {
            named("removeAnnotation").with("annotation", annotation_value(annotation))
        }
        Operation::ChangeAnnotation { from, to } => named("changeAnnotation")
            .with("from", annotation_value(from))
            .with("to", annotation_value(to)),
    }
    .finish()
}

impl Reader {
    fn offset(&mut self) -> Read<CharOffset> {
        self.one("offset", |offset| u32::try_from(offset.as_u64()?).ok())
            .map(CharOffset)
    }

    fn id_or_null(&mut self, name: &str) -> Read<Option<Id>> {
        self.one(name, |value| match value {
            Value::Null => Some(None),
            value => Id::parse(value.as_str()?).map(Some),
        })
    }

    fn name(&mut self) -> Read<Arc<str>> {
        self.one("name", |name| name.as_str().map(Arc::from))
    }

    fn runs(&mut self, name: &str) -> Read<Arc<[MarkRun]>> {
        runs_from(self.needed(name)?).map(Arc::from)
    }

    fn style(&mut self, name: &str) -> Read<StyleRef> {
        self.one(name, |style| StyleRef::from_name(style.as_str()?))
    }
}

fn operation_from(value: Value) -> Read<Operation> {
    let mut reader = Reader::of(value, OPERATION)?;
    let name = reader.text("type")?.unwrap_or_default();
    let operation = match name.as_str() {
        "insertText" => Operation::InsertText {
            node: reader.id("node")?,
            offset: reader.offset()?,
            text: reader.some_text()?.ok_or(Unreadable(OPERATION))?,
        },
        "deleteText" => Operation::DeleteText {
            node: reader.id("node")?,
            offset: reader.offset()?,
            text: reader.some_text()?.ok_or(Unreadable(OPERATION))?,
        },
        "formatText" => Operation::FormatText {
            node: reader.id("node")?,
            offset: reader.offset()?,
            from: reader.runs("from")?,
            to: reader.runs("to")?,
        },
        "insertNode" => Operation::InsertNode {
            after: reader.id_or_null("after")?,
            node: Arc::new(node_from(reader.needed("node")?)?),
        },
        "removeNode" => Operation::RemoveNode {
            after: reader.id_or_null("after")?,
            node: Arc::new(node_from(reader.needed("node")?)?),
        },
        "moveNode" => Operation::MoveNode {
            node: reader.id("node")?,
            from_parent: reader.id_or_null("fromParent")?,
            from_after: reader.id_or_null("fromAfter")?,
            to_parent: reader.id_or_null("toParent")?,
            to_after: reader.id_or_null("toAfter")?,
        },
        "setStyle" => Operation::SetStyle {
            node: reader.id("node")?,
            from: reader.style("from")?,
            to: reader.style("to")?,
        },
        "setAttribute" => Operation::SetAttribute {
            node: reader.id("node")?,
            name: reader.name()?,
            from: reader.take("from"),
            to: reader.take("to"),
        },
        "setDetail" => Operation::SetDetail {
            name: reader.name()?,
            from: reader.take("from"),
            to: reader.take("to"),
        },
        "setNodeAnnotations" => Operation::SetNodeAnnotations {
            node: reader.id("node")?,
            from: annotations_from(reader.take("from"))?,
            to: annotations_from(reader.take("to"))?,
        },
        "insertAnnotation" => {
            Operation::InsertAnnotation(Arc::new(annotation_from(reader.needed("annotation")?)?))
        }
        "removeAnnotation" => {
            Operation::RemoveAnnotation(Arc::new(annotation_from(reader.needed("annotation")?)?))
        }
        "changeAnnotation" => Operation::ChangeAnnotation {
            from: Arc::new(annotation_from(reader.needed("from")?)?),
            to: Arc::new(annotation_from(reader.needed("to")?)?),
        },
        _ => return Err(Unreadable(OPERATION)),
    };
    reader.end()?;
    Ok(operation)
}
