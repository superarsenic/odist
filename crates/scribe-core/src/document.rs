use crate::{Annotation, Attributes, Id, Node};
use rpds::HashTrieMapSync;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    pub(crate) id: Id,
    pub(crate) roots: Arc<[Id]>,
    pub(crate) nodes: HashTrieMapSync<Id, Arc<Node>>,
    pub(crate) annotations: HashTrieMapSync<Id, Arc<Annotation>>,
    pub(crate) details: Attributes,
}

impl Document {
    pub fn empty(id: Id) -> Self {
        Self {
            id,
            roots: Arc::default(),
            nodes: HashTrieMapSync::new_sync(),
            annotations: HashTrieMapSync::new_sync(),
            details: Attributes::default(),
        }
    }

    pub fn id(&self) -> Id {
        self.id
    }

    pub fn roots(&self) -> &[Id] {
        &self.roots
    }

    pub fn node(&self, id: Id) -> Option<&Arc<Node>> {
        self.nodes.get(&id)
    }

    pub fn annotation(&self, id: Id) -> Option<&Arc<Annotation>> {
        self.annotations.get(&id)
    }

    pub fn details(&self) -> &Attributes {
        &self.details
    }

    pub fn siblings(&self, parent: Option<Id>) -> &[Id] {
        match parent {
            Some(parent) => self.node(parent).map_or(&[], |node| node.children()),
            None => self.roots(),
        }
    }
}
