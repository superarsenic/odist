use crate::{Id, Marks};
use serde_json::Value;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AnnotationRole {
    Range,
    Insertion,
    Deletion,
    Formatting,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AnnotationMark {
    pub annotation: Id,
    pub role: AnnotationRole,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Annotation {
    pub id: Id,
    pub kind: Arc<str>,
    pub author: Id,
    pub created_ms: i64,
    pub parent: Option<Id>,
    pub text: Arc<str>,
    pub former_look: Option<Arc<Marks>>,
    pub data: Value,
}
