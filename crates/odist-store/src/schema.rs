use crate::StoreError;
use std::fs::File;
use std::io::{ErrorKind, Read};
use std::path::Path;

pub const APPLICATION_ID: u32 = 0x5343_5242;
pub const SCHEMA_VERSION: u32 = 100;

pub(crate) const CHECKED_TABLES: [&str; 7] = [
    "state",
    "documents",
    "nodes",
    "annotations",
    "details",
    "settings",
    "log",
];

pub(crate) const SCHEMA: &str = "
CREATE TABLE state (
    only_row INTEGER PRIMARY KEY CHECK (only_row = 1),
    base BLOB NOT NULL,
    current BLOB NOT NULL
) STRICT;
CREATE TABLE documents (
    doc_id BLOB PRIMARY KEY,
    created_ms INTEGER NOT NULL,
    check_value BLOB NOT NULL,
    log_length INTEGER NOT NULL DEFAULT 0,
    log_agent BLOB,
    log_seq INTEGER
) STRICT, WITHOUT ROWID;
CREATE TABLE nodes (
    node_id BLOB PRIMARY KEY,
    doc_id BLOB NOT NULL REFERENCES documents(doc_id),
    parent_id BLOB,
    position BLOB NOT NULL,
    kind TEXT NOT NULL,
    style TEXT,
    attributes TEXT,
    meta TEXT,
    annotations TEXT,
    text TEXT,
    runs TEXT
) STRICT, WITHOUT ROWID;
CREATE TABLE annotations (
    annotation_id BLOB PRIMARY KEY,
    doc_id BLOB NOT NULL REFERENCES documents(doc_id),
    kind TEXT NOT NULL,
    author BLOB NOT NULL,
    created_ms INTEGER NOT NULL,
    parent_id BLOB,
    text TEXT NOT NULL,
    former_look TEXT,
    data TEXT
) STRICT, WITHOUT ROWID;
CREATE TABLE details (
    doc_id BLOB NOT NULL REFERENCES documents(doc_id),
    name TEXT NOT NULL,
    value TEXT NOT NULL,
    PRIMARY KEY (doc_id, name)
) STRICT, WITHOUT ROWID;
CREATE TABLE assets (
    asset_id TEXT PRIMARY KEY,
    type TEXT NOT NULL,
    bytes BLOB NOT NULL
) STRICT;
CREATE TABLE settings (
    scope BLOB NOT NULL,
    key TEXT NOT NULL,
    value TEXT NOT NULL,
    PRIMARY KEY (scope, key)
) STRICT, WITHOUT ROWID;
CREATE TABLE log (
    ord INTEGER PRIMARY KEY,
    doc_id BLOB NOT NULL REFERENCES documents(doc_id),
    agent BLOB NOT NULL,
    seq INTEGER NOT NULL,
    seq_len INTEGER NOT NULL,
    transaction_id BLOB NOT NULL,
    author BLOB NOT NULL,
    parents TEXT NOT NULL,
    origin TEXT NOT NULL,
    timestamp_ms INTEGER NOT NULL,
    operations TEXT NOT NULL,
    step TEXT,
    selections TEXT,
    UNIQUE (agent, seq)
) STRICT;
";

pub(crate) const ADD_STEPS: &str = "
ALTER TABLE log ADD COLUMN step TEXT;
ALTER TABLE log ADD COLUMN selections TEXT;
";

const HEADER_LENGTH: usize = 100;
const SQLITE_MAGIC: &[u8] = b"SQLite format 3\0";
const VERSION_AT: usize = 60;
const APPLICATION_ID_AT: usize = 68;

pub(crate) fn check_format(application_id: u32, version: u32) -> Result<(), StoreError> {
    if application_id != APPLICATION_ID {
        return Err(StoreError::NotAnOdistFile);
    }
    match version {
        SCHEMA_VERSION => Ok(()),
        version if version > SCHEMA_VERSION => Err(StoreError::NewerFormat(version)),
        version => Err(StoreError::OlderFormat(version)),
    }
}

pub(crate) fn numbers_in_header(path: &Path) -> Result<(u32, u32), StoreError> {
    let mut header = [0; HEADER_LENGTH];
    let read = File::open(path)?.read_exact(&mut header);
    read.map_err(|error| match error.kind() {
        ErrorKind::UnexpectedEof => StoreError::NotAnOdistFile,
        _ => error.into(),
    })?;
    let number_at = |at: usize| {
        let bytes = header.get(at..at + 4)?;
        Some(u32::from_be_bytes(bytes.try_into().ok()?))
    };
    match (number_at(APPLICATION_ID_AT), number_at(VERSION_AT)) {
        (Some(id), Some(version)) if header.starts_with(SQLITE_MAGIC) => Ok((id, version)),
        _ => Err(StoreError::NotAnOdistFile),
    }
}

pub(crate) fn check_header(path: &Path) -> Result<(), StoreError> {
    let (id, version) = numbers_in_header(path)?;
    check_format(id, version)
}
