use crate::encoding::{node_from, node_value};
use crate::{Annotation, Document, DocumentParts, Id, Node, Text};
use serde_json::{Map, Value, json};
use std::sync::Arc;

pub const REVISIONS: &str = "revisions";

const SHOWN: &str = "shown";
const EMPTY_AT: &str = "emptyAt";
const LIST: &str = "revisions";
const ID: &str = "id";
const NAME: &str = "name";
const CREATED: &str = "created";
const CONTENT: &str = "content";
const MARKS: &str = "annotations";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Revision {
    pub id: Id,
    pub name: String,
    pub created_ms: i64,
    pub(super) hidden: Option<Value>,
    pub(super) marks: Option<Value>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Record {
    pub(super) shown: Id,
    pub(super) empty_at: Option<u32>,
    pub(super) revisions: Vec<Revision>,
}

impl Record {
    pub(super) fn of(annotation: &Annotation) -> Option<Self> {
        if &*annotation.kind != REVISIONS {
            return None;
        }
        let data = annotation.data.as_object()?;
        let revisions: Vec<Revision> = data
            .get(LIST)?
            .as_array()?
            .iter()
            .filter_map(revision_from)
            .collect();
        let shown = id_in(data, SHOWN)?;
        let is_known = revisions.iter().any(|revision| revision.id == shown);
        let empty_at = data.get(EMPTY_AT).and_then(Value::as_u64);
        is_known.then_some(Self {
            shown,
            empty_at: empty_at.and_then(|offset| u32::try_from(offset).ok()),
            revisions,
        })
    }

    pub(super) fn value(&self) -> Value {
        let mut data = Map::new();
        data.insert(SHOWN.into(), self.shown.to_string().into());
        if let Some(offset) = self.empty_at {
            data.insert(EMPTY_AT.into(), offset.into());
        }
        let revisions = self.revisions.iter().map(revision_value);
        data.insert(LIST.into(), revisions.collect());
        data.into()
    }

    pub(super) fn has_a_choice(&self) -> bool {
        self.revisions.len() > 1
    }

    pub(super) fn next_name(&self) -> String {
        let is_free = |name: &String| self.revisions.iter().all(|other| other.name != *name);
        let first = self.revisions.len() + 1;
        (first..=first * 2)
            .map(numbered)
            .find(is_free)
            .unwrap_or_else(|| numbered(first))
    }
}

pub(super) fn numbered(number: usize) -> String {
    format!("Revision {number}")
}

fn id_in(data: &Map<String, Value>, name: &str) -> Option<Id> {
    Id::parse(data.get(name)?.as_str()?)
}

fn revision_from(value: &Value) -> Option<Revision> {
    let data = value.as_object()?;
    Some(Revision {
        id: id_in(data, ID)?,
        name: data.get(NAME)?.as_str()?.to_owned(),
        created_ms: data.get(CREATED)?.as_i64()?,
        hidden: data.get(CONTENT).cloned(),
        marks: data.get(MARKS).cloned(),
    })
}

fn revision_value(revision: &Revision) -> Value {
    let mut value = json!({
        ID: revision.id.to_string(),
        NAME: revision.name,
        CREATED: revision.created_ms,
    });
    if let (Some(data), Some(content)) = (value.as_object_mut(), &revision.hidden) {
        data.insert(CONTENT.into(), content.clone());
        if let Some(marks) = &revision.marks {
            data.insert(MARKS.into(), marks.clone());
        }
    }
    value
}

pub(super) fn content_value(content: &Document) -> Value {
    let mut nodes = Vec::new();
    let mut open: Vec<Id> = content.roots().iter().rev().copied().collect();
    while let Some(node) = open.pop().and_then(|id| content.node(id)) {
        nodes.push(node_value(node));
        open.extend(node.children().iter().rev().copied());
    }
    nodes.into()
}

pub(super) fn content_from(value: &Value) -> Option<Document> {
    let nodes = value.as_array()?.iter().cloned();
    let nodes: Vec<Node> = nodes.map(node_from).collect::<Result<_, _>>().ok()?;
    Document::from_parts(DocumentParts::in_order(Id::generate(), nodes)).ok()
}

pub(super) fn empty_content() -> Document {
    let paragraph = Node::paragraph(Text::default());
    let parts = DocumentParts::in_order(Id::generate(), vec![paragraph]);
    Document::from_parts(parts).unwrap_or_else(|_| Document::with_one_paragraph(Id::generate()))
}

pub(super) fn with_record(annotation: &Annotation, record: &Record) -> Arc<Annotation> {
    Arc::new(Annotation {
        data: record.value(),
        ..annotation.clone()
    })
}
