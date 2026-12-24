use crate::database::Database;
use crate::loading::load;
use crate::saved_rows::ChangedRows;
use crate::saved_rows::SavedRows;
use crate::saving::{Changes, write_assets};
use crate::{StoreError, log};
use rusqlite::{Connection, OptionalExtension, params};
use scribe_core::{Document, EventRef, Id, LogEntry};
use scribe_interchange::{Asset, assets_used_by};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub struct DocumentStore {
    database: Option<Database>,
    saved: Document,
    rows: SavedRows,
    head: Option<EventRef>,
    set_aside: Vec<PathBuf>,
}

type Setting = (Vec<u8>, String, String);

fn now_ms() -> i64 {
    let passed = SystemTime::now().duration_since(UNIX_EPOCH);
    let passed = passed.map(|passed| passed.as_millis()).unwrap_or_default();
    i64::try_from(passed).unwrap_or_default()
}

fn settings(connection: &Connection) -> Result<Vec<Setting>, StoreError> {
    let mut query = connection.prepare("SELECT scope, key, value FROM settings")?;
    let settings = query.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
    Ok(settings.collect::<rusqlite::Result<_>>()?)
}

impl DocumentStore {
    pub fn create(path: &Path, document: &Document, assets: &[Asset]) -> Result<Self, StoreError> {
        Self::create_with(path, document, assets, &[])
    }

    fn create_with(
        path: &Path,
        document: &Document,
        assets: &[Asset],
        settings: &[Setting],
    ) -> Result<Self, StoreError> {
        document.validate()?;
        let mut rows = SavedRows::default();
        let (database, set_aside) = Database::create(path, |transaction| {
            transaction.execute(
                "INSERT INTO documents (doc_id, created_ms, check_value) VALUES (?, ?, zeroblob(16))",
                params![document.id().to_bytes(), now_ms()],
            )?;
            write_assets(transaction, assets)?;
            let changes = Changes {
                saved: &Document::empty(document.id()),
                rows: &SavedRows::default(),
                wanted: document,
            };
            rows.apply(changes.write(transaction)?);
            let query = "INSERT INTO settings (scope, key, value) VALUES (?, ?, ?)";
            let mut write = transaction.prepare(query)?;
            for (scope, key, value) in settings {
                write.execute(params![scope, key, value])?;
            }
            Ok(())
        })?;
        Ok(Self {
            database: Some(database),
            saved: document.clone(),
            rows,
            head: None,
            set_aside,
        })
    }

    pub fn open(path: &Path) -> Result<Self, StoreError> {
        let database = Database::open(path)?;
        let connection = database.connection();
        let loaded = load(connection)?;
        Ok(Self {
            head: log::head(connection, loaded.document.id())?,
            saved: loaded.document,
            rows: loaded.rows,
            set_aside: Vec::new(),
            database: Some(database),
        })
    }

    pub fn document(&self) -> &Document {
        &self.saved
    }

    pub fn head(&self) -> Option<EventRef> {
        self.head
    }

    pub fn was_left_open(&self) -> bool {
        self.database.as_ref().is_some_and(Database::was_left_open)
    }

    pub fn is_journal_missing(&self) -> bool {
        self.database
            .as_ref()
            .is_some_and(Database::is_journal_missing)
    }

    pub fn journals_set_aside(&self) -> &[PathBuf] {
        &self.set_aside
    }

    pub fn is_read_only(&self) -> bool {
        self.database.as_ref().is_none_or(Database::is_read_only)
    }

    fn database(&self) -> Result<&Database, StoreError> {
        let closed = || StoreError::Unreachable("the file is closed".to_owned());
        self.database.as_ref().ok_or_else(closed)
    }

    fn connection(&self) -> Result<&Connection, StoreError> {
        self.database().map(Database::connection)
    }

    #[cfg(test)]
    pub(crate) fn connection_mut(&mut self) -> &mut Connection {
        self.database.as_mut().unwrap().connection_mut()
    }

    #[cfg(test)]
    pub(crate) fn settle(&mut self) -> Result<(), StoreError> {
        self.database.as_mut().unwrap().settle()
    }

    pub fn next_sequence(&self, agent: Id) -> Result<u64, StoreError> {
        log::next_sequence(self.connection()?, agent)
    }

    pub fn log(&self) -> Result<Vec<LogEntry>, StoreError> {
        log::read(self.connection()?, self.saved.id())
    }

    pub fn save(
        &mut self,
        document: &Document,
        entries: &[LogEntry],
        assets: &[Asset],
    ) -> Result<(), StoreError> {
        if document.id() != self.saved.id() {
            return Err(StoreError::OtherDocument);
        }
        let changes = Changes {
            saved: &self.saved,
            rows: &self.rows,
            wanted: document,
        };
        let database = self.database.as_mut().ok_or(StoreError::Missing)?;
        let mut changed = ChangedRows::default();
        let committed = database.write(|transaction| {
            write_assets(transaction, assets)?;
            changed = changes.write(transaction)?;
            if entries.is_empty() && !changed.is_empty() {
                return Err(StoreError::ChangeWithoutLog);
            }
            log::append(transaction, document.id(), entries)
        });
        if committed.is_err() && !self.holds(entries) {
            return committed;
        }
        self.rows.apply(changed);
        self.saved = document.clone();
        self.head = entries.last().map(|newest| newest.event).or(self.head);
        Ok(())
    }

    fn holds(&self, entries: &[LogEntry]) -> bool {
        let head = self.connection().and_then(|connection| {
            let is_settled = connection.is_autocommit();
            let head = is_settled.then(|| log::head(connection, self.saved.id()));
            head.transpose().map(Option::flatten)
        });
        let newest = entries.last().map(|entry| entry.event);
        newest.is_some() && newest != self.head && head == Ok(newest)
    }

    pub fn asset(&self, id: &str) -> Result<Option<Asset>, StoreError> {
        let query = "SELECT type, bytes FROM assets WHERE asset_id = ?";
        let found = self.connection()?.query_row(query, [id], |row| {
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

    pub fn copy_without_history(&self, path: &Path) -> Result<(), StoreError> {
        let used = assets_used_by(&self.saved).into_iter();
        let assets = used.filter_map(|id| self.asset(id).transpose());
        let assets: Vec<Asset> = assets.collect::<Result<_, _>>()?;
        let settings = settings(self.connection()?)?;
        Self::create_with(path, &self.saved, &assets, &settings)?.close()
    }

    pub fn close(mut self) -> Result<(), StoreError> {
        self.database.take().map_or(Ok(()), Database::close)
    }
}

impl Drop for DocumentStore {
    fn drop(&mut self) {
        self.database.take().map(Database::close);
    }
}
