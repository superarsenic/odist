use crate::{Annotation, AnnotationSet, CharOffset, Id, MarkRun, Node, Position, StyleRef, Text};
use serde_json::Value;
use std::sync::Arc;
use thiserror::Error;

#[derive(Clone, Debug, PartialEq, Eq)]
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
        from: AnnotationSet,
        to: AnnotationSet,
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Bias {
    Before,
    #[default]
    After,
}

impl Operation {
    #[must_use]
    pub fn invert(&self) -> Self {
        match self.clone() {
            Self::InsertText { node, offset, text } => Self::DeleteText { node, offset, text },
            Self::DeleteText { node, offset, text } => Self::InsertText { node, offset, text },
            Self::FormatText {
                node,
                offset,
                from: to,
                to: from,
            } => Self::FormatText {
                node,
                offset,
                from,
                to,
            },
            Self::InsertNode { after, node } => Self::RemoveNode { after, node },
            Self::RemoveNode { after, node } => Self::InsertNode { after, node },
            Self::MoveNode {
                node,
                from_parent: to_parent,
                from_after: to_after,
                to_parent: from_parent,
                to_after: from_after,
            } => Self::MoveNode {
                node,
                from_parent,
                from_after,
                to_parent,
                to_after,
            },
            Self::SetStyle {
                node,
                from: to,
                to: from,
            } => Self::SetStyle { node, from, to },
            Self::SetAttribute {
                node,
                name,
                from: to,
                to: from,
            } => Self::SetAttribute {
                node,
                name,
                from,
                to,
            },
            Self::SetDetail {
                name,
                from: to,
                to: from,
            } => Self::SetDetail { name, from, to },
            Self::SetNodeAnnotations {
                node,
                from: to,
                to: from,
            } => Self::SetNodeAnnotations { node, from, to },
            Self::InsertAnnotation(annotation) => Self::RemoveAnnotation(annotation),
            Self::RemoveAnnotation(annotation) => Self::InsertAnnotation(annotation),
            Self::ChangeAnnotation { from: to, to: from } => Self::ChangeAnnotation { from, to },
        }
    }

    pub fn map_position(&self, position: Position, bias: Bias) -> Option<Position> {
        let before = position.offset.0;
        let after = match self {
            Self::InsertText { node, offset, text } if *node == position.node => {
                let shifts = offset.0 < before || (offset.0 == before && bias == Bias::After);
                before + if shifts { text.len().0 } else { 0 }
            }
            Self::DeleteText { node, offset, text } if *node == position.node => {
                before - before.saturating_sub(offset.0).min(text.len().0)
            }
            Self::RemoveNode { node, .. } if node.id == position.node => return None,
            _ => before,
        };
        Some(Position::new(position.node, after))
    }

    pub fn sequence_length(&self) -> u64 {
        match self {
            Self::InsertText { text, .. } | Self::DeleteText { text, .. } => text.len().0.into(),
            _ => 1,
        }
    }
}
