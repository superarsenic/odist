use crate::chapter_type::{ChapterType, refuse_other_types};
use crate::database::Database;
use crate::loading::{asset_in, load};
use crate::saved_rows::ChangedRows;
use crate::saved_rows::SavedRows;
use crate::saving::{Changes, write_assets};
use crate::working_copy::{Leftover, Outgoing, Publication, Sent, WorkingCopy};
use crate::{StoreError, log};
use odist_core::{Document, EventRef, Id, LogEntry};
use odist_interchange::{Asset, assets_used_by};
use rusqlite::{Connection, params};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub struct DocumentStore {
    database: Option<Database>,
    saved: Document,
    rows: SavedRows,
    head: Option<EventRef>,
    has_saved: bool,
    set_aside: Vec<PathBuf>,
    copy: Option<WorkingCopy>,
    leftover: Leftover,
}

pub(crate) type Setting = (Vec<u8>, String, String);

pub(crate) struct NewFile<'a> {
    pub(crate) document: &'a Document,
    pub(crate) created_ms: i64,
    pub(crate) assets: &'a [Asset],
    pub(crate) settings: &'a [Setting],
    pub(crate) log: &'a [LogEntry],
}

impl<'a> NewFile<'a> {
    fn of(document: &'a Document, assets: &'a [Asset], settings: &'a [Setting]) -> Self {
        Self {
            document,
            created_ms: now_ms(),
            assets,
            settings,
            log: &[],
        }
    }
}

pub(crate) fn now_ms() -> i64 {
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
        Self::create_with(path, &NewFile::of(document, assets, &[]))
    }

    pub(crate) fn create_with(path: &Path, file: &NewFile) -> Result<Self, StoreError> {
        let document = file.document;
        document.validate()?;
        let mut rows = SavedRows::default();
        let (database, set_aside) = Database::create(path, |transaction| {
            transaction.execute(
                "INSERT INTO documents (doc_id, created_ms, check_value) VALUES (?, ?, zeroblob(16))",
                params![document.id().to_bytes(), file.created_ms],
            )?;
            write_assets(transaction, file.assets)?;
            let changes = Changes {
                saved: &Document::empty(document.id()),
                rows: &SavedRows::default(),
                wanted: document,
            };
            rows.apply(changes.write(transaction)?);
            let query = "INSERT INTO settings (scope, key, value) VALUES (?, ?, ?)";
            let mut write = transaction.prepare(query)?;
            for (scope, key, value) in file.settings {
                write.execute(params![scope, key, value])?;
            }
            log::append(transaction, document.id(), file.log)
        })?;
        Ok(Self {
            database: Some(database),
            saved: document.clone(),
            rows,
            head: file.log.last().map(|newest| newest.event),
            has_saved: false,
            set_aside,
            copy: None,
            leftover: Leftover::default(),
        })
    }

    pub fn open(path: &Path) -> Result<Self, StoreError> {
        refuse_other_types(path)?;
        let database = Database::open(path)?;
        let connection = database.connection();
        ChapterType::in_file(connection)?.must_be_text()?;
        let loaded = load(connection)?;
        Ok(Self {
            head: log::head(connection, loaded.document.id())?,
            has_saved: false,
            saved: loaded.document,
            rows: loaded.rows,
            set_aside: Vec::new(),
            copy: None,
            leftover: Leftover::default(),
            database: Some(database),
        })
    }

    pub fn create_through_copy(
        path: &Path,
        work_folder: &Path,
        document: &Document,
        assets: &[Asset],
    ) -> Result<Self, StoreError> {
        let copy = WorkingCopy::of(path, work_folder)?;
        let _lock = copy.lock()?;
        let mut copy = copy.for_new()?;
        let created = Self::create(copy.file(), document, assets).and_then(|mut store| {
            copy.publish(store.database_mut()?)?;
            Ok(store)
        });
        match created {
            Ok(mut store) => {
                store.copy = Some(copy);
                Ok(store)
            }
            Err(error) => {
                copy.remove().ok();
                Err(error)
            }
        }
    }

    pub fn open_through_copy(path: &Path, work_folder: &Path) -> Result<Self, StoreError> {
        let copy = WorkingCopy::of(path, work_folder)?;
        let _lock = copy.lock()?;
        refuse_other_types(path)?;
        let (mut copy, leftover) = copy.prepare()?;
        let opened = Self::open(copy.file()).and_then(|store| {
            copy.opened(store.database()?)?;
            Ok(store)
        });
        match opened {
            Ok(mut store) => {
                store.copy = Some(copy);
                store.leftover = leftover;
                Ok(store)
            }
            Err(error) => {
                if !leftover.is_still_unpublished {
                    copy.remove().ok();
                }
                Err(error)
            }
        }
    }

    pub fn is_working_copy(&self) -> bool {
        self.copy.is_some()
    }

    pub fn leftover(&self) -> &Leftover {
        &self.leftover
    }

    pub fn has_unpublished_changes(&self) -> Result<bool, StoreError> {
        match &self.copy {
            Some(copy) => copy.has_unpublished_changes(self.database()?),
            None => Ok(false),
        }
    }

    pub fn publish(&mut self) -> Result<Publication, StoreError> {
        self.shorten_what_is_published();
        match (&mut self.copy, &mut self.database) {
            (Some(copy), Some(database)) => copy.publish(database),
            _ => Ok(Publication::default()),
        }
    }

    fn shorten_what_is_published(&mut self) {
        if self.has_unpublished_changes() == Ok(true) {
            self.forget_old_changes().ok();
        }
    }

    pub(crate) fn start_publishing(&mut self) -> Result<Option<Outgoing>, StoreError> {
        self.shorten_what_is_published();
        match (&self.copy, &mut self.database) {
            (Some(copy), Some(database)) => copy.start_publishing(database),
            _ => Ok(None),
        }
    }

    pub(crate) fn finish_publishing(&mut self, sent: Sent) -> Result<Publication, StoreError> {
        let copy = self.copy.as_mut().ok_or(StoreError::Missing)?;
        copy.finish_publishing(sent)
    }

    pub fn merge_problem(&self) -> Option<&StoreError> {
        self.database.as_ref()?.merge_problem()
    }

    pub fn merge_again(&mut self) -> Result<(), StoreError> {
        self.database_mut()?.merge_again()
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
        let is_protected = self.copy.as_ref().is_some_and(WorkingCopy::is_protected);
        is_protected || self.database.as_ref().is_none_or(Database::is_read_only)
    }

    fn database(&self) -> Result<&Database, StoreError> {
        let closed = || StoreError::Unreachable("the file is closed".to_owned());
        self.database.as_ref().ok_or_else(closed)
    }

    fn database_mut(&mut self) -> Result<&mut Database, StoreError> {
        let closed = || StoreError::Unreachable("the file is closed".to_owned());
        self.database.as_mut().ok_or_else(closed)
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

    pub fn recent_changes(&self) -> Result<Vec<LogEntry>, StoreError> {
        log::recent(self.connection()?, self.saved.id())
    }

    fn forget_old_changes(&mut self) -> Result<(), StoreError> {
        let id = self.saved.id();
        if self.is_read_only() || !self.has_saved {
            return Ok(());
        }
        let database = self.database_mut()?;
        if log::holds_old_changes(database.connection(), id)? {
            database.write(|transaction| log::forget_old_changes(transaction, id))?;
        }
        Ok(())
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
        if self.is_read_only() {
            return Err(StoreError::ReadOnly);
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
            log::append(transaction, document.id(), entries)?;
            if log::is_too_long(transaction, document.id())? {
                log::forget_old_changes(transaction, document.id())?;
            }
            Ok(())
        });
        if committed.is_err() && !self.holds(entries) {
            return committed;
        }
        self.rows.apply(changed);
        self.saved = document.clone();
        self.has_saved = true;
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
        asset_in(self.connection()?, id)
    }

    pub fn copy_without_history(&self, path: &Path) -> Result<(), StoreError> {
        let settings = settings(self.connection()?)?;
        let used = assets_used_by(&self.saved).into_iter();
        let assets = used.filter_map(|id| self.asset(id).transpose());
        let assets: Vec<Asset> = assets.collect::<Result<_, _>>()?;
        Self::create_with(path, &NewFile::of(&self.saved, &assets, &settings))?
            .close()
            .map(|_| ())
    }

    pub fn save_copy(
        &self,
        path: &Path,
        document: &Document,
        new_assets: &[Asset],
    ) -> Result<Vec<String>, StoreError> {
        let settings = self.connection().and_then(settings).unwrap_or_default();
        let mut assets = new_assets.to_vec();
        let known: HashSet<String> = new_assets.iter().map(Asset::id).collect();
        let mut missing = Vec::new();
        let used = assets_used_by(document).into_iter();
        for id in used.filter(|id| !known.contains(*id)) {
            match self.asset(id) {
                Ok(Some(asset)) => assets.push(asset),
                Ok(None) | Err(_) => missing.push(id.to_owned()),
            }
        }
        Self::create_with(path, &NewFile::of(document, &assets, &settings))?.close()?;
        Ok(missing)
    }

    pub fn close(mut self) -> Result<Publication, StoreError> {
        self.finish()
    }

    fn finish(&mut self) -> Result<Publication, StoreError> {
        if self.copy.is_none() {
            self.forget_old_changes().ok();
        }
        let published = self.publish();
        let Some(database) = self.database.take() else {
            return published;
        };
        let Some(copy) = self.copy.take() else {
            return database.close().and(published);
        };
        let lock = copy.lock();
        let closed = database.close();
        if lock.is_ok() && closed.is_ok() && published.is_ok() {
            copy.remove().ok();
        }
        published
    }
}

impl Drop for DocumentStore {
    fn drop(&mut self) {
        self.finish().ok();
    }
}
