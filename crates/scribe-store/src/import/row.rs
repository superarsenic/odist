use scribe_core::Id;
use serde_json::{Map, Value};

pub(super) struct FormerRow {
    pub(super) id: Id,
    pub(super) parent: Option<Id>,
    pub(super) kind: String,
    pub(super) style: Option<String>,
    pub(super) text: Vec<u8>,
    pub(super) marks: Option<Vec<u8>>,
    pub(super) attributes: Option<Option<Value>>,
    pub(super) overrides: Option<Option<Value>>,
    pub(super) meta: Option<Option<Value>>,
    pub(super) annotations: Option<Value>,
}

impl FormerRow {
    pub(super) fn write_place(&self, element: &mut Map<String, Value>) {
        element.insert("id".to_owned(), self.id.to_string().into());
        if let Some(parent) = self.parent {
            element.insert("parent".to_owned(), parent.to_string().into());
        }
        if let Some(annotations) = &self.annotations {
            element.insert("annotations".to_owned(), annotations.clone());
        }
    }
}
