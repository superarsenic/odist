use super::journal;
use super::locks::is_locked;
use crate::StoreError;
use crate::files::{self, if_present, with_suffix};
use crate::schema::{APPLICATION_ID, numbers_in_header};
use rusqlite::config::DbConfig;
use rusqlite::types::Value as Cell;
use rusqlite::{Connection, OpenFlags, Row, params};
use std::fs;
use std::path::{Path, PathBuf};

pub(super) const NEWEST_VERSION: u32 = 20;

const JOURNALS: [&str; 2] = ["-wal", "-journal"];
const ATTEMPTS: u32 = 3;
const SOUND: &str = "ok";
const COPY_NAME: &str = "original.scribe";

pub(super) struct FormerFile {
    connection: Connection,
    copy: PathBuf,
}

fn check(application_id: u32, version: u32) -> Result<(), StoreError> {
    match version {
        _ if application_id != APPLICATION_ID => Err(StoreError::NotAScribeFile),
        0 => Err(StoreError::NotAScribeFile),
        version if version > NEWEST_VERSION => Err(StoreError::NewerFormat(version)),
        _ => Ok(()),
    }
}

fn copy_once(path: &Path, copy: &Path, with_journal: bool) -> Result<bool, StoreError> {
    let suffixes = ["", JOURNALS[0], JOURNALS[1]];
    let wanted = suffixes.into_iter();
    let wanted = wanted.filter(|suffix| with_journal || suffix.is_empty());
    let mut copied = Vec::new();
    for suffix in wanted {
        let from = with_suffix(path, suffix);
        let to = with_suffix(copy, suffix);
        if_present(fs::remove_file(&to))?;
        let present = if_present(from.metadata())?.is_some();
        let fingerprint = match present {
            true => Some(files::copy(&from, &to)?),
            false => None,
        };
        copied.push((from, fingerprint));
    }
    for (from, fingerprint) in copied {
        if if_present(files::fingerprint(&from))? != fingerprint {
            return Ok(false);
        }
    }
    Ok(true)
}

pub(crate) fn copy_to(
    path: &Path,
    folder: &Path,
    with_journal: bool,
) -> Result<PathBuf, StoreError> {
    let copy = folder.join(COPY_NAME);
    for _ in 0..ATTEMPTS {
        if is_locked(path)? {
            return Err(StoreError::InUse);
        }
        if copy_once(path, &copy, with_journal)? {
            return Ok(copy);
        }
    }
    Err(StoreError::InUse)
}

pub(crate) fn connect(copy: &Path) -> Result<Connection, StoreError> {
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let connection = Connection::open_with_flags(copy, flags)?;
    for (option, is_on) in [
        (DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true),
        (DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false),
        (DbConfig::SQLITE_DBCONFIG_ENABLE_TRIGGER, false),
        (DbConfig::SQLITE_DBCONFIG_ENABLE_VIEW, false),
    ] {
        connection.set_db_config(option, is_on)?;
    }
    Ok(connection)
}

pub(crate) fn has_unreadable_journal(
    connection: &Connection,
    copy: &Path,
) -> Result<bool, StoreError> {
    let query = "PRAGMA wal_checkpoint(PASSIVE)";
    let pages: i64 = connection.query_row(query, [], |row| row.get(1))?;
    let pages = usize::try_from(pages).unwrap_or_default();
    Ok(journal::holds_more_than(copy, pages)?)
}

impl FormerFile {
    pub(super) fn open(path: &Path, folder: &Path, with_journal: bool) -> Result<Self, StoreError> {
        let (application_id, version) = numbers_in_header(path)?;
        check(application_id, version)?;
        let copy = copy_to(path, folder, with_journal)?;
        let connection = connect(&copy)?;
        let number = |query: &str| connection.query_row(query, [], |row| row.get::<_, u32>(0));
        check(
            number("PRAGMA application_id")?,
            number("PRAGMA user_version")?,
        )?;
        Ok(Self { connection, copy })
    }

    pub(super) fn has_unreadable_journal(&self) -> Result<bool, StoreError> {
        has_unreadable_journal(&self.connection, &self.copy)
    }

    pub(super) fn has(&self, table: &str) -> Result<bool, StoreError> {
        let query = "SELECT count(*) FROM sqlite_schema WHERE type = 'table' AND name = ?";
        let count: u32 = self
            .connection
            .query_row(query, [table], |row| row.get(0))?;
        Ok(count > 0)
    }

    pub(super) fn check(&self, table: &str) -> Result<(), StoreError> {
        let query = format!("PRAGMA quick_check({table})");
        let found: String = self.connection.query_row(&query, [], |row| row.get(0))?;
        match &*found {
            SOUND => Ok(()),
            _ => Err(StoreError::Unreadable(found)),
        }
    }

    pub(super) fn rows<T>(
        &self,
        query: &str,
        document: Option<&[u8]>,
        read: impl FnMut(&Row) -> rusqlite::Result<T>,
    ) -> Result<Vec<T>, StoreError> {
        let mut query = self.connection.prepare(query)?;
        let rows = match document {
            Some(document) => query.query_map(params![document], read)?.collect(),
            None => query.query_map([], read)?.collect::<rusqlite::Result<_>>(),
        };
        Ok(rows?)
    }
}

pub(super) fn bytes(cell: Cell) -> Option<Vec<u8>> {
    match cell {
        Cell::Null => None,
        Cell::Blob(bytes) => Some(bytes),
        Cell::Text(text) => Some(text.into_bytes()),
        Cell::Integer(number) => Some(number.to_string().into_bytes()),
        Cell::Real(number) => Some(number.to_string().into_bytes()),
    }
}
