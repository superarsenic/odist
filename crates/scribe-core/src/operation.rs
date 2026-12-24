use crate::{Annotation, CharOffset, Id, MarkRun, Node, StyleRef, Text};
use serde_json::Value;
use std::sync::Arc;
use thiserror::Error;

#[derive(Clone, Debug, PartialEq)]
pub enum Operation {
    InsertText {
        node: Id,
        offset: CharOffset,
        text: Text,
    },
    DeleteText {
        node: Id,
        offset: CharOffset,
        text: Text,
    },
    FormatText {
        node: Id,
        offset: CharOffset,
        from: Arc<[MarkRun]>,
        to: Arc<[MarkRun]>,
    },
    InsertNode {
        after: Option<Id>,
        node: Arc<Node>,
    },
    RemoveNode {
        after: Option<Id>,
        node: Arc<Node>,
    },
    MoveNode {
        node: Id,
        from_parent: Option<Id>,
        from_after: Option<Id>,
        to_parent: Option<Id>,
        to_after: Option<Id>,
    },
    SetStyle {
        node: Id,
        from: StyleRef,
        to: StyleRef,
    },
    SetAttribute {
        node: Id,
        name: Arc<str>,
        from: Option<Value>,
        to: Option<Value>,
    },
    SetDetail {
        name: Arc<str>,
        from: Option<Value>,
        to: Option<Value>,
    },
    SetNodeAnnotations {
        node: Id,
        from: Arc<[crate::AnnotationMark]>,
        to: Arc<[crate::AnnotationMark]>,
    },
    InsertAnnotation(Arc<Annotation>),
    RemoveAnnotation(Arc<Annotation>),
    ChangeAnnotation {
        from: Arc<Annotation>,
        to: Arc<Annotation>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum ApplyError {
    #[error("the node does not exist")]
    NodeNotFound,
    #[error("the node already exists")]
    NodeAlreadyExists,
    #[error("the offset lies outside the text")]
    OffsetOutOfRange,
    #[error("the document holds something else than the operation expects")]
    ContentMismatch,
    #[error("the operation changes nothing")]
    EmptyOperation,
    #[error("the operation would break the structure of the document")]
    InvalidStructure,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bias {
    Before,
    After,
}
