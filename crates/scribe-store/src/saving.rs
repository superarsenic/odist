use crate::StoreError;
use crate::position_key::PositionKey;
use crate::sibling_keys::missing_keys;
use rusqlite::{Statement, Transaction, params};
use scribe_core::encoding::{annotations_value, marks_value, runs_value};
use scribe_core::{Attributes, Document, Id, IdMap, Node, StyleRef};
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
    pub(crate) positions: &'a IdMap<PositionKey>,
    pub(crate) wanted: &'a Document,
}

#[derive(Default)]
pub(crate) struct Written {
    assigned: IdMap<PositionKey>,
    removed: Vec<Id>,
    rows: usize,
}

impl Written {
    pub(crate) fn is_empty(&self) -> bool {
        self.rows == 0
    }

    pub(crate) fn update(self, positions: &mut IdMap<PositionKey>) {
        for id in self.removed {
            positions.remove(&id);
        }
        positions.extend(self.assigned);
    }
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
    pub(crate) fn write(&self, transaction: &Transaction) -> Result<Written, StoreError> {
        let mut written = Written::default();
        self.write_nodes(transaction, &mut written)?;
        written.rows += self.write_annotations(transaction)?;
        written.rows += self.write_details(transaction)?;
        Ok(written)
    }

    fn write_nodes(
        &self,
        transaction: &Transaction,
        written: &mut Written,
    ) -> Result<(), StoreError> {
        let mut remove = transaction.prepare_cached("DELETE FROM nodes WHERE node_id = ?")?;
        for id in self.positions.keys() {
            if self.wanted.node(*id).is_none() {
                written.rows += remove.execute([id.to_bytes()])?;
                written.removed.push(*id);
            }
        }
        let mut write = transaction.prepare_cached(WRITE_NODE)?;
        let mut open = vec![None];
        while let Some(parent) = open.pop() {
            let siblings = self.wanted.siblings(parent);
            self.assign_positions(parent, siblings, &mut written.assigned);
            for node in siblings.iter().filter_map(|id| self.wanted.node(*id)) {
                if node.is_container() {
                    open.push(Some(node.id));
                }
                let moved = written.assigned.get(&node.id);
                let is_changed = self.saved.node(node.id).is_none_or(|before| {
                    !Arc::ptr_eq(before, node) && differ_beyond_their_children(before, node)
                });
                if !is_changed && moved.is_none() {
                    continue;
                }
                let missing = || StoreError::Unreachable("a node has no position".to_owned());
                let position = moved.or_else(|| self.positions.get(&node.id));
                written.rows += self.write_node(&mut write, node, position.ok_or_else(missing)?)?;
            }
        }
        Ok(())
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
            self.positions.get(&before.id).map(|key| &**key)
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
    ) -> Result<usize, StoreError> {
        let style = (node.style != StyleRef::default()).then(|| node.style.name());
        let text = node.text();
        Ok(statement.execute(params![
            node.id.to_bytes(),
            self.wanted.id().to_bytes(),
            node.parent.map(Id::to_bytes),
            position,
            node.kind.name(),
            style,
            written_attributes(&node.attributes),
            written_attributes(&node.meta),
            written(annotations_value(&node.annotations)),
            text.map(|text| text.as_str()),
            written(text.and_then(|text| runs_value(text.runs()))),
        ])?)
    }

    fn write_annotations(&self, transaction: &Transaction) -> Result<usize, StoreError> {
        let mut rows = 0;
        let query = "DELETE FROM annotations WHERE annotation_id = ?";
        let mut remove = transaction.prepare_cached(query)?;
        for annotation in self.saved.annotations() {
            if self.wanted.annotation(annotation.id).is_none() {
                rows += remove.execute([annotation.id.to_bytes()])?;
            }
        }
        let mut write = transaction.prepare_cached(WRITE_ANNOTATION)?;
        for annotation in self.wanted.annotations() {
            if self.saved.annotation(annotation.id) == Some(annotation) {
                continue;
            }
            let data = Some(&annotation.data).filter(|data| !data.is_null());
            rows += write.execute(params![
                annotation.id.to_bytes(),
                self.wanted.id().to_bytes(),
                &*annotation.kind,
                annotation.author.to_bytes(),
                annotation.created_ms,
                annotation.parent.map(Id::to_bytes),
                &*annotation.text,
                written(annotation.former_look.as_deref().map(marks_value)),
                written(data.cloned()),
            ])?;
        }
        Ok(rows)
    }

    fn write_details(&self, transaction: &Transaction) -> Result<usize, StoreError> {
        let mut rows = 0;
        let document = self.wanted.id().to_bytes();
        let (before, after) = (self.saved.details(), self.wanted.details());
        let query = "DELETE FROM details WHERE doc_id = ? AND name = ?";
        let mut remove = transaction.prepare_cached(query)?;
        for (name, _) in before.iter().filter(|(name, _)| after.get(name).is_none()) {
            rows += remove.execute(params![document, name])?;
        }
        let mut write = transaction.prepare_cached(WRITE_DETAIL)?;
        for (name, value) in after.iter() {
            if before.get(name) != Some(value) {
                rows += write.execute(params![document, name, value.to_string()])?;
            }
        }
        Ok(rows)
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
