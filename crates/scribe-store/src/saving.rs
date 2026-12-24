use crate::StoreError;
use crate::check::CheckValue;
use crate::position_key::PositionKey;
use crate::saved_rows::{ANNOTATIONS, ChangedRows, DETAILS, NODES, SavedRows, StoredNode};
use crate::sibling_keys::missing_keys;
use rusqlite::{Statement, Transaction, params};
use scribe_core::encoding::{annotations_value, marks_value, runs_value};
use scribe_core::{Annotation, Attributes, Document, Id, IdMap, Node, StyleRef};
use scribe_interchange::Asset;
use serde_json::{Map, Value};
use std::sync::Arc;

const WRITE_NODE: &str = "INSERT INTO nodes (node_id, doc_id, parent_id, position, kind, style, \
    attributes, meta, annotations, text, runs) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) \
    ON CONFLICT (node_id) DO UPDATE SET parent_id = excluded.parent_id, \
    position = excluded.position, kind = excluded.kind, style = excluded.style, \
    attributes = excluded.attributes, meta = excluded.meta, \
    annotations = excluded.annotations, text = excluded.text, runs = excluded.runs";

const WRITE_ANNOTATION: &str = "INSERT INTO annotations (annotation_id, doc_id, kind, author, \
    created_ms, parent_id, text, former_look, data) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?) \
    ON CONFLICT (annotation_id) DO UPDATE SET kind = excluded.kind, author = excluded.author, \
    created_ms = excluded.created_ms, parent_id = excluded.parent_id, text = excluded.text, \
    former_look = excluded.former_look, data = excluded.data";

const WRITE_DETAIL: &str = "INSERT INTO details (doc_id, name, value) VALUES (?, ?, ?) \
    ON CONFLICT (doc_id, name) DO UPDATE SET value = excluded.value";

pub(crate) struct Changes<'a> {
    pub(crate) saved: &'a Document,
    pub(crate) rows: &'a SavedRows,
    pub(crate) wanted: &'a Document,
}

fn written(value: Option<Value>) -> Option<String> {
    value.map(|value| value.to_string())
}

fn written_attributes(attributes: &Attributes) -> Option<String> {
    let entries = attributes.iter();
    let entries: Map<String, Value> = entries
        .map(|(name, value)| (name.to_owned(), value.clone()))
        .collect();
    (!entries.is_empty()).then(|| Value::Object(entries).to_string())
}

fn differ_beyond_their_children(one: &Node, other: &Node) -> bool {
    one.parent != other.parent
        || one.kind != other.kind
        || one.style != other.style
        || one.attributes != other.attributes
        || one.meta != other.meta
        || one.annotations != other.annotations
        || one.is_container() != other.is_container()
        || (!one.is_container() && one.content != other.content)
}

impl Changes<'_> {
    pub(crate) fn write(&self, transaction: &Transaction) -> Result<ChangedRows, StoreError> {
        let changed = ChangedRows {
            nodes: self.write_nodes(transaction)?,
            annotations: self.write_annotations(transaction)?,
            details: self.write_details(transaction)?,
        };
        let query = "UPDATE documents SET check_value = ? WHERE doc_id = ?";
        if !changed.is_empty() {
            let sum = self.rows.sum_after(&changed).to_bytes();
            let mut write = transaction.prepare_cached(query)?;
            write.execute(params![sum, self.wanted.id().to_bytes()])?;
        }
        Ok(changed)
    }

    fn write_nodes(
        &self,
        transaction: &Transaction,
    ) -> Result<Vec<(Id, Option<StoredNode>)>, StoreError> {
        let mut changed = Vec::new();
        let mut remove = transaction.prepare_cached("DELETE FROM nodes WHERE node_id = ?")?;
        let is_gone = |id: &Id| self.wanted.node(*id).is_none();
        for id in self.rows.node_ids().filter(is_gone) {
            remove.execute([id.to_bytes()])?;
            changed.push((id, None));
        }
        let mut assigned = IdMap::default();
        let mut write = transaction.prepare_cached(WRITE_NODE)?;
        let mut open = vec![None];
        while let Some(parent) = open.pop() {
            let siblings = self.wanted.siblings(parent);
            self.assign_positions(parent, siblings, &mut assigned);
            for node in siblings.iter().filter_map(|id| self.wanted.node(*id)) {
                if node.is_container() {
                    open.push(Some(node.id));
                }
                let moved = assigned.remove(&node.id);
                let is_changed = self.saved.node(node.id).is_none_or(|before| {
                    !Arc::ptr_eq(before, node) && differ_beyond_their_children(before, node)
                });
                if !is_changed && moved.is_none() {
                    continue;
                }
                let missing = || StoreError::Unreachable("a node has no position".to_owned());
                let position = moved.or_else(|| self.rows.position(node.id).cloned());
                let position = position.ok_or_else(missing)?;
                let check = self.write_node(&mut write, node, &position)?;
                changed.push((node.id, Some(StoredNode { position, check })));
            }
        }
        Ok(changed)
    }

    fn assign_positions(
        &self,
        parent: Option<Id>,
        siblings: &[Id],
        assigned: &mut IdMap<PositionKey>,
    ) {
        let was_here = parent.is_none_or(|parent| self.saved.node(parent).is_some());
        if was_here && self.saved.siblings(parent) == siblings {
            return;
        }
        let known = |id: &Id| {
            let before = self.saved.node(*id).filter(|node| node.parent == parent)?;
            self.rows.position(before.id).map(|key| &**key)
        };
        let known: Vec<Option<&[u8]>> = siblings.iter().map(known).collect();
        let missing = missing_keys(&known).into_iter();
        assigned.extend(missing.filter_map(|(index, key)| Some((*siblings.get(index)?, key))));
    }

    fn write_node(
        &self,
        statement: &mut Statement,
        node: &Node,
        position: &[u8],
    ) -> Result<CheckValue, StoreError> {
        let id = node.id.to_bytes();
        let parent = node.parent.map(Id::to_bytes);
        let kind = node.kind.name();
        let style = (node.style != StyleRef::default()).then(|| node.style.name());
        let attributes = written_attributes(&node.attributes);
        let meta = written_attributes(&node.meta);
        let annotations = written(annotations_value(&node.annotations));
        let text = node.text().map(|text| text.as_str());
        let runs = written(node.text().and_then(|text| runs_value(text.runs())));
        let document = self.wanted.id().to_bytes();
        statement.execute(params![
            id,
            document,
            parent,
            position,
            kind,
            style,
            attributes,
            meta,
            annotations,
            text,
            runs,
        ])?;
        let fields = [
            Some(&id[..]),
            parent.as_ref().map(|parent| &parent[..]),
            Some(position),
            Some(kind.as_bytes()),
            style.as_ref().map(|style| style.as_bytes()),
            attributes.as_ref().map(String::as_bytes),
            meta.as_ref().map(String::as_bytes),
            annotations.as_ref().map(String::as_bytes),
            text.map(str::as_bytes),
            runs.as_ref().map(String::as_bytes),
        ];
        Ok(CheckValue::of_fields(NODES, fields))
    }

    fn write_annotations(
        &self,
        transaction: &Transaction,
    ) -> Result<Vec<(Id, Option<CheckValue>)>, StoreError> {
        let mut changed = Vec::new();
        let query = "DELETE FROM annotations WHERE annotation_id = ?";
        let mut remove = transaction.prepare_cached(query)?;
        for annotation in self.saved.annotations() {
            if self.wanted.annotation(annotation.id).is_none() {
                remove.execute([annotation.id.to_bytes()])?;
                changed.push((annotation.id, None));
            }
        }
        let mut write = transaction.prepare_cached(WRITE_ANNOTATION)?;
        for annotation in self.wanted.annotations() {
            if self.saved.annotation(annotation.id) != Some(annotation) {
                let check = self.write_annotation(&mut write, annotation)?;
                changed.push((annotation.id, Some(check)));
            }
        }
        Ok(changed)
    }

    fn write_annotation(
        &self,
        statement: &mut Statement,
        annotation: &Annotation,
    ) -> Result<CheckValue, StoreError> {
        let id = annotation.id.to_bytes();
        let author = annotation.author.to_bytes();
        let created = annotation.created_ms;
        let parent = annotation.parent.map(Id::to_bytes);
        let look = written(annotation.former_look.as_deref().map(marks_value));
        let data = Some(&annotation.data).filter(|data| !data.is_null());
        let data = written(data.cloned());
        let (kind, text) = (&*annotation.kind, &*annotation.text);
        let document = self.wanted.id().to_bytes();
        statement.execute(params![
            id, document, kind, author, created, parent, text, look, data,
        ])?;
        let fields = [
            Some(&id[..]),
            Some(kind.as_bytes()),
            Some(&author[..]),
            Some(&created.to_be_bytes()[..]),
            parent.as_ref().map(|parent| &parent[..]),
            Some(text.as_bytes()),
            look.as_ref().map(String::as_bytes),
            data.as_ref().map(String::as_bytes),
        ];
        Ok(CheckValue::of_fields(ANNOTATIONS, fields))
    }

    fn write_details(
        &self,
        transaction: &Transaction,
    ) -> Result<Vec<(String, Option<CheckValue>)>, StoreError> {
        let mut changed = Vec::new();
        let document = self.wanted.id().to_bytes();
        let (before, after) = (self.saved.details(), self.wanted.details());
        let query = "DELETE FROM details WHERE doc_id = ? AND name = ?";
        let mut remove = transaction.prepare_cached(query)?;
        for (name, _) in before.iter().filter(|(name, _)| after.get(name).is_none()) {
            remove.execute(params![document, name])?;
            changed.push((name.to_owned(), None));
        }
        let mut write = transaction.prepare_cached(WRITE_DETAIL)?;
        for (name, value) in after.iter() {
            if before.get(name) != Some(value) {
                let value = value.to_string();
                write.execute(params![document, name, value])?;
                let fields = [Some(name.as_bytes()), Some(value.as_bytes())];
                let check = CheckValue::of_fields(DETAILS, fields);
                changed.push((name.to_owned(), Some(check)));
            }
        }
        Ok(changed)
    }
}

pub(crate) fn write_assets(transaction: &Transaction, assets: &[Asset]) -> Result<(), StoreError> {
    let query = "INSERT INTO assets (asset_id, type, bytes) VALUES (?, ?, ?) \
        ON CONFLICT (asset_id) DO NOTHING";
    let mut write = transaction.prepare_cached(query)?;
    for asset in assets {
        write.execute(params![asset.id(), asset.media_type, &*asset.bytes])?;
    }
    Ok(())
}
