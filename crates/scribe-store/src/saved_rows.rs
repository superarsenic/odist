use crate::check::CheckValue;
use crate::position_key::PositionKey;
use scribe_core::{Id, IdMap};
use std::collections::HashMap;

pub(crate) const NODES: &str = "nodes";
pub(crate) const ANNOTATIONS: &str = "annotations";
pub(crate) const DETAILS: &str = "details";

pub(crate) struct StoredNode {
    pub(crate) position: PositionKey,
    pub(crate) check: CheckValue,
}

#[derive(Default)]
pub(crate) struct SavedRows {
    pub(crate) sum: CheckValue,
    nodes: IdMap<StoredNode>,
    annotations: IdMap<CheckValue>,
    details: HashMap<String, CheckValue>,
}

#[derive(Default)]
pub(crate) struct ChangedRows {
    pub(crate) nodes: Vec<(Id, Option<StoredNode>)>,
    pub(crate) annotations: Vec<(Id, Option<CheckValue>)>,
    pub(crate) details: Vec<(String, Option<CheckValue>)>,
}

impl ChangedRows {
    pub(crate) fn is_empty(&self) -> bool {
        self.nodes.is_empty() && self.annotations.is_empty() && self.details.is_empty()
    }
}

impl SavedRows {
    pub(crate) fn node_ids(&self) -> impl Iterator<Item = Id> {
        self.nodes.keys().copied()
    }

    pub(crate) fn position(&self, id: Id) -> Option<&PositionKey> {
        self.nodes.get(&id).map(|node| &node.position)
    }

    fn replace(&mut self, before: Option<CheckValue>, after: Option<CheckValue>) {
        let rest = before.map_or(self.sum, |row| self.sum.without(row));
        self.sum = after.map_or(rest, |row| rest.with(row));
    }

    pub(crate) fn set_node(&mut self, id: Id, row: Option<StoredNode>) {
        let after = row.as_ref().map(|row| row.check);
        let before = match row {
            Some(row) => self.nodes.insert(id, row),
            None => self.nodes.remove(&id),
        };
        self.replace(before.map(|row| row.check), after);
    }

    pub(crate) fn set_annotation(&mut self, id: Id, after: Option<CheckValue>) {
        let before = match after {
            Some(row) => self.annotations.insert(id, row),
            None => self.annotations.remove(&id),
        };
        self.replace(before, after);
    }

    pub(crate) fn set_detail(&mut self, name: &str, after: Option<CheckValue>) {
        let before = match after {
            Some(row) => self.details.insert(name.to_owned(), row),
            None => self.details.remove(name),
        };
        self.replace(before, after);
    }

    pub(crate) fn sum_after(&self, changed: &ChangedRows) -> CheckValue {
        let nodes = changed.nodes.iter().map(|(id, row)| {
            let before = self.nodes.get(id).map(|row| row.check);
            (before, row.as_ref().map(|row| row.check))
        });
        let annotations = changed.annotations.iter();
        let annotations = annotations.map(|(id, row)| (self.annotations.get(id).copied(), *row));
        let details = changed.details.iter();
        let details = details.map(|(name, row)| (self.details.get(name).copied(), *row));
        let all = nodes.chain(annotations).chain(details);
        all.fold(self.sum, |sum, (before, after)| {
            let rest = before.map_or(sum, |row| sum.without(row));
            after.map_or(rest, |row| rest.with(row))
        })
    }

    pub(crate) fn apply(&mut self, changed: ChangedRows) {
        for (id, row) in changed.nodes {
            self.set_node(id, row);
        }
        for (id, row) in changed.annotations {
            self.set_annotation(id, row);
        }
        for (name, row) in changed.details {
            self.set_detail(&name, row);
        }
    }
}
