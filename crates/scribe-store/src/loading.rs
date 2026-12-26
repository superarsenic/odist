use crate::StoreError;
use crate::check::CheckValue;
use crate::saved_rows::{ANNOTATIONS, DETAILS, NODES, SavedRows, StoredNode};
use rusqlite::types::{FromSql, FromSqlResult, ValueRef};
use rusqlite::{Connection, OptionalExtension, Row};
use scribe_core::encoding::{annotations_from, marks_from, text_from};
use scribe_core::{
    Annotation, Attributes, Content, Document, DocumentParts, Id, Node, NodeKind, StyleRef,
};
use scribe_interchange::Asset;
use serde_json::Value;
use std::collections::HashSet;
use std::sync::Arc;

pub(crate) struct Loaded {
    pub(crate) document: Document,
    pub(crate) rows: SavedRows,
}

pub(crate) struct StoredId(pub(crate) Id);

impl FromSql for StoredId {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        <[u8; 16]>::column_result(value).map(|bytes| Self(Id::from_bytes(bytes)))
    }
}

fn unreadable(what: impl Into<String>) -> StoreError {
    StoreError::Unreadable(what.into())
}

fn id(row: &Row, column: usize) -> Result<Id, StoreError> {
    Ok(row.get::<_, StoredId>(column)?.0)
}

fn optional_id(row: &Row, column: usize) -> Result<Option<Id>, StoreError> {
    Ok(row.get::<_, Option<StoredId>>(column)?.map(|id| id.0))
}

pub(crate) fn optional_json(row: &Row, column: usize) -> Result<Option<Value>, StoreError> {
    let text: Option<String> = row.get(column)?;
    Ok(text.map(|text| serde_json::from_str(&text)).transpose()?)
}

pub(crate) fn json(row: &Row, column: usize) -> Result<Value, StoreError> {
    let text: String = row.get(column)?;
    Ok(serde_json::from_str(&text)?)
}

fn attributes(row: &Row, column: usize) -> Result<Attributes, StoreError> {
    match optional_json(row, column)? {
        None => Ok(Attributes::default()),
        Some(Value::Object(entries)) => Ok(entries.into_iter().collect()),
        Some(_) => Err(unreadable("the attributes of a node")),
    }
}

pub(crate) fn asset_in(connection: &Connection, id: &str) -> Result<Option<Asset>, StoreError> {
    let query = "SELECT type, bytes FROM assets WHERE asset_id = ?";
    let found = connection.query_row(query, [id], |row| {
        Ok(Asset {
            media_type: row.get(0)?,
            bytes: row.get::<_, Vec<u8>>(1)?.into(),
        })
    });
    let found = found.optional()?;
    if found.as_ref().is_some_and(|asset| asset.id() != id) {
        return Err(StoreError::Unreadable(format!("the picture {id}")));
    }
    Ok(found)
}

pub(crate) fn load(connection: &Connection) -> Result<Loaded, StoreError> {
    let query = "SELECT doc_id, check_value FROM documents ORDER BY created_ms, doc_id LIMIT 1";
    let (document, expected) = connection.query_row(query, [], |row| {
        Ok((row.get::<_, StoredId>(0)?.0, row.get(1)?))
    })?;
    let mut rows = SavedRows::default();
    let nodes = load_nodes(connection, document, &mut rows)?;
    let parts = DocumentParts {
        annotations: load_annotations(connection, document, &mut rows)?,
        details: load_details(connection, document, &mut rows)?,
        ..DocumentParts::in_order(document, nodes)
    };
    let document = Document::from_parts(parts)?;
    if rows.sum != CheckValue::from_bytes(expected) {
        return Err(unreadable("its rows do not match their check value"));
    }
    Ok(Loaded { document, rows })
}

fn load_nodes(
    connection: &Connection,
    document: Id,
    rows: &mut SavedRows,
) -> Result<Vec<Node>, StoreError> {
    const COLUMNS: usize = 10;
    let mut query = connection.prepare(
        "SELECT node_id, parent_id, position, kind, style, attributes, meta, annotations, text, \
         runs FROM nodes WHERE doc_id = ? ORDER BY position, node_id",
    )?;
    let mut found = query.query([document.to_bytes()])?;
    let mut nodes = Vec::new();
    while let Some(row) = found.next()? {
        let node = node_from(row)?;
        let stored = StoredNode {
            position: row.get::<_, Vec<u8>>(2)?.into(),
            check: CheckValue::of_row(NODES, row, COLUMNS)?,
        };
        rows.set_node(node.id, Some(stored));
        nodes.push(node);
    }
    let parents: HashSet<Id> = nodes.iter().filter_map(|node| node.parent).collect();
    for node in nodes.iter_mut().filter(|node| parents.contains(&node.id)) {
        if node.content != Content::Leaf {
            return Err(unreadable("the content of a node"));
        }
        node.content = Content::Children(Arc::default());
    }
    Ok(nodes)
}

fn node_from(row: &Row) -> Result<Node, StoreError> {
    let kind: String = row.get(3)?;
    let style: Option<String> = row.get(4)?;
    let style = style.map(|name| {
        let known = StyleRef::from_name(&name);
        known.ok_or_else(|| unreadable(format!("the style {name}")))
    });
    let text: Option<String> = row.get(8)?;
    let content = match (text, optional_json(row, 9)?) {
        (Some(text), runs) => Content::Text(text_from(&text, runs)?),
        (None, None) => Content::Leaf,
        (None, Some(_)) => return Err(unreadable("the content of a node")),
    };
    Ok(Node {
        id: id(row, 0)?,
        parent: optional_id(row, 1)?,
        kind: NodeKind::from_name(&kind),
        style: style.transpose()?.unwrap_or_default(),
        attributes: attributes(row, 5)?,
        meta: attributes(row, 6)?,
        annotations: annotations_from(optional_json(row, 7)?)?,
        content,
    })
}

fn load_annotations(
    connection: &Connection,
    document: Id,
    saved: &mut SavedRows,
) -> Result<Vec<Annotation>, StoreError> {
    const COLUMNS: usize = 8;
    let mut query = connection.prepare(
        "SELECT annotation_id, kind, author, created_ms, parent_id, text, former_look, data \
         FROM annotations WHERE doc_id = ?",
    )?;
    let mut rows = query.query([document.to_bytes()])?;
    let mut annotations = Vec::new();
    while let Some(row) = rows.next()? {
        let look = optional_json(row, 6)?.map(marks_from).transpose()?;
        annotations.push(Annotation {
            id: id(row, 0)?,
            kind: row.get::<_, String>(1)?.into(),
            author: id(row, 2)?,
            created_ms: row.get(3)?,
            parent: optional_id(row, 4)?,
            text: row.get::<_, String>(5)?.into(),
            former_look: look.map(Arc::new),
            data: optional_json(row, 7)?.unwrap_or_default(),
        });
        let check = CheckValue::of_row(ANNOTATIONS, row, COLUMNS)?;
        saved.set_annotation(id(row, 0)?, Some(check));
    }
    Ok(annotations)
}

fn load_details(
    connection: &Connection,
    document: Id,
    saved: &mut SavedRows,
) -> Result<Attributes, StoreError> {
    const COLUMNS: usize = 2;
    let mut query = connection.prepare("SELECT name, value FROM details WHERE doc_id = ?")?;
    let mut rows = query.query([document.to_bytes()])?;
    let mut details = Vec::new();
    while let Some(row) = rows.next()? {
        let name: String = row.get(0)?;
        saved.set_detail(&name, Some(CheckValue::of_row(DETAILS, row, COLUMNS)?));
        details.push((name, json(row, 1)?));
    }
    Ok(details.into_iter().collect())
}
