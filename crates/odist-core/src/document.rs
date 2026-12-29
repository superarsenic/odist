use crate::id_map::{SharedIdMap, SharedIdSet};
use crate::order::BlockOrder;
use crate::table::KnownTables;
use crate::{Annotation, Attributes, Content, Id, Node, Reviewer, StructureError, Text, attribute};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

#[derive(Clone, Debug)]
pub struct Document {
    pub(crate) id: Id,
    pub(crate) roots: Arc<[Id]>,
    pub(crate) nodes: SharedIdMap<Node>,
    pub(crate) noted: SharedIdSet,
    pub(crate) annotations: SharedIdMap<Annotation>,
    pub(crate) details: Attributes,
    pub(crate) order: Arc<OnceLock<BlockOrder>>,
    pub(crate) tables: Arc<KnownTables>,
    pub(crate) reviewer: Option<Arc<Reviewer>>,
}

fn has_link_to(text: &Text, document: &str) -> bool {
    let mut links = text
        .runs()
        .iter()
        .filter_map(|run| run.marks.link.as_deref());
    links.any(|link| link.contains(document))
}

#[derive(Clone, Debug)]
pub struct DocumentParts {
    pub id: Id,
    pub roots: Vec<Id>,
    pub nodes: Vec<Node>,
    pub annotations: Vec<Annotation>,
    pub details: Attributes,
}

impl DocumentParts {
    pub fn in_order(id: Id, mut nodes: Vec<Node>) -> Self {
        let mut children: HashMap<Option<Id>, Vec<Id>> = HashMap::new();
        for node in &nodes {
            children.entry(node.parent).or_default().push(node.id);
        }
        for node in nodes.iter_mut().filter(|node| node.is_container()) {
            let held = children.remove(&Some(node.id)).unwrap_or_default();
            node.content = Content::Children(held.into());
        }
        Self {
            id,
            roots: children.remove(&None).unwrap_or_default(),
            nodes,
            annotations: Vec::new(),
            details: Attributes::default(),
        }
    }
}

impl Document {
    pub fn empty(id: Id) -> Self {
        Self {
            id,
            roots: Arc::default(),
            nodes: SharedIdMap::default(),
            noted: SharedIdSet::default(),
            annotations: SharedIdMap::default(),
            details: Attributes::default(),
            order: Arc::default(),
            tables: Arc::default(),
            reviewer: None,
        }
    }

    pub fn with_one_paragraph(id: Id) -> Self {
        let paragraph = Node::paragraph(Text::default());
        let mut document = Self::empty(id);
        document.roots = [paragraph.id].into();
        document.put_node(Arc::new(paragraph));
        document
    }

    pub fn from_nodes(id: Id, roots: Vec<Id>, nodes: Vec<Node>) -> Result<Self, StructureError> {
        Self::from_parts(DocumentParts {
            id,
            roots,
            nodes,
            annotations: Vec::new(),
            details: Attributes::default(),
        })
    }

    pub fn from_parts(parts: DocumentParts) -> Result<Self, StructureError> {
        let mut document = Self::empty(parts.id);
        document.roots = parts.roots.into();
        document.details = parts.details;
        for node in parts.nodes {
            if document.node(node.id).is_some() {
                return Err(StructureError::DuplicateNode(node.id));
            }
            document.put_node(Arc::new(node));
        }
        for annotation in parts.annotations {
            if document.annotation(annotation.id).is_some() {
                return Err(StructureError::InvalidAnnotation(annotation.id));
            }
            document
                .annotations
                .insert_mut(annotation.id, Arc::new(annotation));
        }
        document.validate()?;
        Ok(document)
    }

    pub(crate) fn put_node(&mut self, node: Arc<Node>) {
        let id = node.id;
        let has_marks = node.has_footnote_marks();
        if has_marks != self.noted.contains(&id) {
            if has_marks {
                self.noted.insert_mut(id);
            } else {
                self.noted.remove_mut(&id);
            }
        }
        self.nodes.insert_mut(id, node);
    }

    pub(crate) fn drop_node(&mut self, id: Id) {
        self.nodes.remove_mut(&id);
        self.noted.remove_mut(&id);
    }

    #[must_use]
    pub fn duplicate(&self) -> Self {
        let id = Id::generate();
        let (former, own) = (self.id.to_string(), id.to_string());
        let mut copy = self.with_id(id);
        for node in self.nodes.values() {
            let Some(text) = node.text().filter(|text| has_link_to(text, &former)) else {
                continue;
            };
            let runs = text.runs().iter().map(|run| {
                let mut run = run.clone();
                let link = run.marks.link.as_deref();
                run.marks.link = link.map(|link| link.replace(&former, &own).into());
                run
            });
            if let Some(text) = Text::from_runs(text.as_str(), runs.collect()) {
                let content = Content::Text(text);
                let node = Node::clone(node);
                copy.put_node(Arc::new(Node { content, ..node }));
            }
        }
        copy
    }

    pub fn with_id(&self, id: Id) -> Self {
        Self { id, ..self.clone() }
    }

    #[must_use]
    pub fn written_by(self, reviewer: Option<Arc<Reviewer>>) -> Self {
        Self { reviewer, ..self }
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

    pub fn node_count(&self) -> usize {
        self.nodes.size()
    }

    pub fn annotation(&self, id: Id) -> Option<&Arc<Annotation>> {
        self.annotations.get(&id)
    }

    pub fn annotations(&self) -> impl Iterator<Item = &Arc<Annotation>> {
        let mut sorted: Vec<&Arc<Annotation>> = self.annotations.values().collect();
        sorted.sort_by_key(|annotation| annotation.id);
        sorted.into_iter()
    }

    pub fn details(&self) -> &Attributes {
        &self.details
    }

    pub fn language(&self) -> Option<&str> {
        let language = self.details.get(attribute::LANGUAGE)?.as_str()?;
        (!language.is_empty()).then_some(language)
    }

    pub fn siblings(&self, parent: Option<Id>) -> &[Id] {
        match parent {
            Some(parent) => self.node(parent).map_or(&[], |node| node.children()),
            None => self.roots(),
        }
    }

    pub fn plain_text(&self) -> String {
        let texts: Vec<&str> = self
            .blocks()
            .map(|node| node.text().map_or("", Text::as_str))
            .collect();
        texts.join("\n")
    }
}

impl Eq for Document {}

impl PartialEq for Document {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.roots == other.roots
            && self.nodes == other.nodes
            && self.annotations == other.annotations
            && self.details == other.details
    }
}
