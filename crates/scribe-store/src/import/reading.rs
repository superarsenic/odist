use super::LeftOut;
use super::element::{Elements, FORMAT, JSON_VERSION, is_readable};
use super::former_file::{FormerFile, bytes};
use super::marks::{read_annotations, read_runs};
use super::row::FormerRow;
use super::tree::build;
use crate::StoreError;
use crate::document_store::Setting;
use rusqlite::Row;
use scribe_core::{Document, Id};
use scribe_interchange::{Asset, from_json};
use serde_json::{Map, Value, json};
use std::collections::HashMap;

const ALL_BLOCKS: &str = "SELECT block_id, parent_id, type, style, CAST(text AS BLOB), marks,
    attrs IS NOT NULL, CASE WHEN json_valid(attrs, 9) THEN json(attrs) END,
    overrides IS NOT NULL, CASE WHEN json_valid(overrides, 9) THEN json(overrides) END,
    meta IS NOT NULL, CASE WHEN json_valid(meta, 9) THEN json(meta) END
    FROM blocks NOT INDEXED WHERE doc_id = ? ORDER BY position, block_id";
const ALL_ANNOTATIONS: &str = "SELECT annotation_id, kind, author, created_ms, parent_id, text,
    former_look, data FROM annotations WHERE doc_id = ? ORDER BY annotation_id";
const LOOK_LENGTH: u64 = 1;

pub(super) struct FormerDocument {
    pub(super) document: Document,
    pub(super) created_ms: i64,
    pub(super) assets: Vec<Asset>,
    pub(super) settings: Vec<Setting>,
}

fn id_from(bytes: &[u8]) -> Result<Id, StoreError> {
    let bytes = bytes.try_into();
    let bytes = bytes.map_err(|_| StoreError::Unreadable("the id of a paragraph".to_owned()))?;
    Ok(Id::from_bytes(bytes))
}

fn stored(row: &Row, column: usize) -> rusqlite::Result<Option<Option<Value>>> {
    let is_present: bool = row.get(column)?;
    let json: Option<String> = row.get(column + 1)?;
    Ok(is_present.then(|| serde_json::from_str(&json?).ok()))
}

type Ids = (Option<Vec<u8>>, Option<Vec<u8>>);

fn read_row(row: &Row) -> rusqlite::Result<(Ids, FormerRow)> {
    let ids = (bytes(row.get(0)?), bytes(row.get(1)?));
    let former = FormerRow {
        id: Id::NIL,
        parent: None,
        kind: row.get(2)?,
        style: row.get(3)?,
        text: bytes(row.get(4)?).unwrap_or_default(),
        marks: bytes(row.get(5)?),
        attributes: stored(row, 6)?,
        overrides: stored(row, 8)?,
        meta: stored(row, 10)?,
        annotations: None,
    };
    Ok((ids, former))
}

fn read_rows(file: &FormerFile, document: &[u8]) -> Result<Vec<FormerRow>, StoreError> {
    file.check("blocks")?;
    let rows = file.rows(ALL_BLOCKS, Some(document), read_row)?.into_iter();
    rows.map(|((id, parent), row)| {
        Ok(FormerRow {
            id: id_from(&id.unwrap_or_default())?,
            parent: parent.as_deref().map(id_from).transpose()?,
            ..row
        })
    })
    .collect()
}

struct Reading<'a> {
    file: &'a FormerFile,
    document: &'a [u8],
    left_out: Vec<LeftOut>,
}

impl Reading<'_> {
    fn table<T>(
        &mut self,
        table: &'static str,
        query: &str,
        is_of_document: bool,
        read: impl FnMut(&Row) -> rusqlite::Result<T>,
    ) -> Result<Vec<T>, StoreError> {
        if !self.file.has(table)? {
            return Ok(Vec::new());
        }
        let document = is_of_document.then_some(self.document);
        let rows = self.file.check(table);
        match rows.and_then(|()| self.file.rows(query, document, read)) {
            Err(StoreError::Unreadable(_)) => {
                self.left_out.push(LeftOut::Table(table));
                Ok(Vec::new())
            }
            rows => rows,
        }
    }

    fn annotate(&mut self, rows: &mut [FormerRow]) -> Result<usize, StoreError> {
        let query = "SELECT block_id, annotations FROM annotated_elements";
        let annotated = self.table("annotated_elements", query, false, |row| {
            Ok((bytes(row.get(0)?), bytes(row.get(1)?)))
        })?;
        let mut places: HashMap<[u8; 16], &mut FormerRow> = rows
            .iter_mut()
            .map(|row| (row.id.to_bytes(), row))
            .collect();
        let mut unreadable = 0;
        for (id, annotations) in annotated {
            let id: Option<[u8; 16]> = id.and_then(|id| id.try_into().ok());
            let Some(row) = id.and_then(|id| places.get_mut(&id)) else {
                continue;
            };
            let read = annotations.and_then(|bytes| read_annotations(&bytes));
            let block = |names: &Value| json!({ "id": Id::NIL.to_string(), "style": "Body", "text": "", "annotations": names });
            row.annotations = read.filter(|names| is_readable(json!({ "blocks": [block(names)] })));
            unreadable += usize::from(row.annotations.is_none());
        }
        Ok(unreadable)
    }

    fn annotations(&mut self, unreadable: usize) -> Result<Vec<Value>, StoreError> {
        let read = |row: &Row| {
            let id = |column: usize| -> rusqlite::Result<Option<String>> {
                let id = bytes(row.get(column)?);
                let id: Option<[u8; 16]> = id.and_then(|id| id.try_into().ok());
                Ok(id.map(|id| Id::from_bytes(id).to_string()))
            };
            let look = bytes(row.get(6)?);
            let has_look = look.is_some();
            let look = look.and_then(|look| read_runs(&look));
            let look = look.map(|mut runs| match runs.is_empty() {
                true => json!({ "length": LOOK_LENGTH }),
                false => runs.swap_remove(0),
            });
            let data: Option<String> = row.get(7)?;
            let has_data = data.is_some();
            let data: Option<Value> = data.and_then(|data| serde_json::from_str(&data).ok());
            let is_complete = look.is_some() == has_look && data.is_some() == has_data;
            let has_parent = !matches!(row.get_ref(4)?, rusqlite::types::ValueRef::Null);
            let parent = id(4)?;
            let is_complete = is_complete && parent.is_some() == has_parent;
            let annotation = json!({
                "id": id(0)?, "kind": row.get::<_, String>(1)?, "author": id(2)?,
                "created": row.get::<_, i64>(3)?, "parent": parent,
                "text": row.get::<_, String>(5)?, "formerLook": look, "data": data,
            });
            Ok(is_complete.then_some(annotation))
        };
        let all = self.table("annotations", ALL_ANNOTATIONS, true, read)?;
        let count = all.len();
        let is_whole = |one: &Value| is_readable(json!({ "annotations": [one] }));
        let read: Vec<Value> = all.into_iter().flatten().filter(is_whole).collect();
        let unreadable = unreadable + count - read.len();
        if unreadable > 0 {
            self.left_out.push(LeftOut::Annotations(unreadable));
        }
        Ok(read)
    }

    fn details(&mut self) -> Result<Map<String, Value>, StoreError> {
        let query = "SELECT name, value FROM details WHERE doc_id = ?";
        let all = self.table("details", query, true, |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut details = Map::new();
        for (name, value) in all {
            if is_readable(json!({ "details": { &*name: value } })) {
                details.insert(name, value.into());
            } else {
                self.left_out.push(LeftOut::Detail(name));
            }
        }
        Ok(details)
    }

    fn assets(&mut self) -> Result<Vec<Asset>, StoreError> {
        let query = "SELECT asset_id, type, bytes FROM assets";
        let all = self.table("assets", query, false, |row| {
            let asset = Asset {
                media_type: row.get(1)?,
                bytes: bytes(row.get(2)?).unwrap_or_default().into(),
            };
            Ok((row.get::<_, String>(0)?, asset))
        })?;
        let (sound, damaged): (Vec<_>, Vec<_>) =
            all.into_iter().partition(|(id, asset)| asset.id() == *id);
        let damaged = damaged.into_iter().map(|(id, _)| LeftOut::Picture(id));
        self.left_out.extend(damaged);
        Ok(sound.into_iter().map(|(_, asset)| asset).collect())
    }

    fn settings(&mut self) -> Result<Vec<Setting>, StoreError> {
        let query = "SELECT scope, key, value FROM settings ORDER BY scope, key";
        self.table("settings", query, false, |row| {
            let scope = bytes(row.get(0)?).unwrap_or_default();
            Ok((scope, row.get(1)?, row.get(2)?))
        })
    }
}

pub(super) type SettingsOfFile = Vec<(String, String)>;

pub(super) fn read_settings(
    file: &FormerFile,
) -> Result<(SettingsOfFile, Vec<LeftOut>), StoreError> {
    let mut reading = Reading {
        file,
        document: &[],
        left_out: Vec::new(),
    };
    let mut of_file = Vec::new();
    for (scope, key, value) in reading.settings()? {
        if scope.is_empty() {
            of_file.push((key, value));
        } else {
            reading.left_out.push(LeftOut::Setting(key));
        }
    }
    if file.has_unreadable_journal()? {
        reading.left_out.push(LeftOut::Journal);
    }
    Ok((of_file, reading.left_out))
}

pub(super) fn read_document(
    file: &FormerFile,
) -> Result<(FormerDocument, Vec<LeftOut>), StoreError> {
    file.check("documents")?;
    let query = "SELECT doc_id, created_ms FROM documents ORDER BY created_ms, doc_id";
    let documents = file.rows(query, None, |row| Ok((bytes(row.get(0)?), row.get(1)?)))?;
    let Some((Some(document), created_ms)) = documents.first() else {
        return Err(StoreError::NotAScribeFile);
    };
    let mut reading = Reading {
        file,
        document,
        left_out: Vec::new(),
    };
    if documents.len() > 1 {
        let others = LeftOut::OtherDocuments(documents.len() - 1);
        reading.left_out.push(others);
    }
    let mut rows = read_rows(file, document)?;
    let query = "SELECT count(*) FROM blocks WHERE doc_id NOT IN (SELECT doc_id FROM documents)";
    let homeless = file.rows(query, None, |row| row.get(0))?;
    match homeless.first().copied().unwrap_or(0_u32) {
        0 => {}
        _ if rows.is_empty() => return Err(StoreError::Unreadable("the paragraphs".to_owned())),
        count => {
            let count = usize::try_from(count).unwrap_or(usize::MAX);
            reading.left_out.push(LeftOut::WithoutPlace(count));
        }
    }
    if file.has_unreadable_journal()? {
        reading.left_out.push(LeftOut::Journal);
    }
    let unreadable = reading.annotate(&mut rows)?;
    let mut elements = Elements::default();
    let tree = build(&rows, &mut elements)?;
    reading.left_out.append(&mut elements.left_out);
    let json = json!({
        "format": FORMAT,
        "version": JSON_VERSION,
        "details": reading.details()?,
        "containers": tree.containers,
        "annotations": reading.annotations(unreadable)?,
        "blocks": tree.blocks,
    });
    let read = from_json(&serde_json::to_vec(&json)?);
    let read = read.map_err(|error| StoreError::Unreadable(error.to_string()))?;
    let former = FormerDocument {
        document: read.document.with_id(id_from(document)?),
        created_ms: *created_ms,
        assets: reading.assets()?,
        settings: reading.settings()?,
    };
    Ok((former, reading.left_out))
}
