use crate::StoreError;
use crate::claim::Claim;
use crate::files::{replace, with_suffix};
use crate::schema::{
    APPLICATION_ID, CHECKED_TABLES, SCHEMA, SCHEMA_VERSION, check_format, check_header,
};
use rusqlite::config::DbConfig;
use rusqlite::{Connection, OpenFlags, Transaction, TransactionBehavior};
use scribe_core::Id;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::Duration;

const MAIN: &str = "main";
const JOURNAL_SUFFIX: &str = "-wal";
const DRAFT_SUFFIX: &str = ".tmp";
const SOUND: &str = "ok";
const LOCK_TIMEOUT: Duration = Duration::from_millis(250);
const LONGEST_PLAIN_PATH: usize = 200;
const VERBATIM: &str = r"\\?\";
const VERBATIM_SHARE: &str = r"\\?\UNC\";
const SHARE: &str = r"\\";

pub(crate) struct Database {
    connection: Connection,
    is_read_only: bool,
    was_left_open: bool,
    _claim: Claim,
}

impl Database {
    pub(crate) fn open(path: &Path) -> Result<Self, StoreError> {
        let path = &reachable(path);
        if path.is_dir() {
            return Err(StoreError::NotAScribeFile);
        }
        let claim = Claim::on(path)?.ok_or(StoreError::InUse)?;
        check_header(path)?;
        let database = Self::connect(path, claim)?;
        check_format(
            database.number("PRAGMA application_id")?,
            database.number("PRAGMA user_version")?,
        )?;
        database.check_pages()?;
        Ok(database)
    }

    pub(crate) fn create(
        path: &Path,
        fill: impl FnOnce(&Transaction) -> Result<(), StoreError>,
    ) -> Result<Self, StoreError> {
        let path = &reachable(path);
        let is_new = match File::create_new(path) {
            Ok(_) => true,
            Err(_)
                if path
                    .metadata()
                    .is_ok_and(|file| file.is_file() && file.len() == 0) =>
            {
                false
            }
            Err(error) => return Err(error.into()),
        };
        let draft = with_suffix(path, &format!(".{}{DRAFT_SUFFIX}", Id::generate()));
        let created = Self::fill(&draft, fill).and_then(|()| Ok(replace(&draft, path)?));
        if let Err(error) = created {
            std::fs::remove_file(&draft).ok();
            if is_new {
                std::fs::remove_file(path).ok();
            }
            return Err(error);
        }
        Self::open(path)
    }

    fn fill(
        path: &Path,
        fill: impl FnOnce(&Transaction) -> Result<(), StoreError>,
    ) -> Result<(), StoreError> {
        File::create_new(path)?;
        let claim = Claim::on(path)?.ok_or(StoreError::InUse)?;
        let mut database = Self::connect(path, claim)?;
        database.write(|transaction| {
            transaction.execute_batch(SCHEMA)?;
            transaction.pragma_update(None, "application_id", APPLICATION_ID)?;
            transaction.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            fill(transaction)
        })?;
        database.close()
    }

    fn connect(path: &Path, claim: Claim) -> Result<Self, StoreError> {
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let was_left_open = has_journal(path);
        let connection = Connection::open_with_flags(path, flags)?;
        for (option, is_on) in [
            (DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true),
            (DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true),
            (DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false),
            (DbConfig::SQLITE_DBCONFIG_ENABLE_TRIGGER, false),
            (DbConfig::SQLITE_DBCONFIG_ENABLE_VIEW, false),
            (DbConfig::SQLITE_DBCONFIG_ENABLE_FKEY, true),
        ] {
            connection.set_db_config(option, is_on)?;
        }
        connection.busy_timeout(LOCK_TIMEOUT)?;
        let database = Self {
            is_read_only: connection.is_readonly(MAIN)?,
            connection,
            was_left_open,
            _claim: claim,
        };
        database.lock()?;
        Ok(database)
    }

    fn lock(&self) -> Result<(), StoreError> {
        self.set("locking_mode", "EXCLUSIVE")?;
        self.set("synchronous", "FULL")?;
        if self.is_read_only {
            self.number("SELECT count(*) FROM sqlite_schema")?;
            return Ok(());
        }
        let locked = self.connection.execute_batch("BEGIN EXCLUSIVE; COMMIT");
        locked.map_err(StoreError::from)
    }

    fn set(&self, name: &str, value: &str) -> Result<(), StoreError> {
        let set = self
            .connection
            .pragma_update_and_check(None, name, value, |_| Ok(()));
        match set {
            Ok(()) | Err(rusqlite::Error::QueryReturnedNoRows) => Ok(()),
            Err(error) => Err(error.into()),
        }
    }

    fn number(&self, query: &str) -> Result<u32, StoreError> {
        Ok(self.connection.query_row(query, [], |row| row.get(0))?)
    }

    fn check_pages(&self) -> Result<(), StoreError> {
        for table in CHECKED_TABLES {
            let query = format!("PRAGMA quick_check({table})");
            let found: String = self.connection.query_row(&query, [], |row| row.get(0))?;
            if found != SOUND {
                return Err(StoreError::Unreadable(found));
            }
        }
        Ok(())
    }

    pub(crate) fn connection(&self) -> &Connection {
        &self.connection
    }

    #[cfg(test)]
    pub(crate) fn connection_mut(&mut self) -> &mut Connection {
        &mut self.connection
    }

    pub(crate) fn is_read_only(&self) -> bool {
        self.is_read_only
    }

    pub(crate) fn was_left_open(&self) -> bool {
        self.was_left_open
    }

    fn keeps_a_journal(&self) -> Result<bool, StoreError> {
        let mode: String = self
            .connection
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))?;
        Ok(mode == "wal")
    }

    pub(crate) fn keep_a_journal(&self) -> Result<(), StoreError> {
        if self.is_read_only {
            return Err(StoreError::ReadOnly);
        }
        if self.keeps_a_journal()? {
            return Ok(());
        }
        self.set("journal_mode", "WAL")
    }

    pub(crate) fn write<T>(
        &mut self,
        change: impl FnOnce(&Transaction) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        self.leave_transaction()?;
        let written = self.write_once(change);
        if written.is_err() {
            self.leave_transaction()?;
        }
        written
    }

    fn write_once<T>(
        &mut self,
        change: impl FnOnce(&Transaction) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        let behavior = TransactionBehavior::Immediate;
        let transaction = self.connection.transaction_with_behavior(behavior)?;
        let changed = change(&transaction)?;
        transaction.commit()?;
        Ok(changed)
    }

    fn leave_transaction(&self) -> Result<(), StoreError> {
        if !self.connection.is_autocommit() {
            self.connection.execute_batch("ROLLBACK")?;
        }
        Ok(())
    }

    pub(crate) fn close(self) -> Result<(), StoreError> {
        if !self.is_read_only && self.keeps_a_journal()? {
            self.set("wal_checkpoint", "TRUNCATE")?;
            self.set("journal_mode", "DELETE")?;
        }
        self.connection.close().map_err(|(_, error)| error.into())
    }
}

fn has_journal(path: &Path) -> bool {
    let journal = with_suffix(path, JOURNAL_SUFFIX).metadata();
    journal.is_ok_and(|journal| journal.len() > 0)
}

fn reachable(path: &Path) -> PathBuf {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
    let is_long = absolute.as_os_str().len() > LONGEST_PLAIN_PATH;
    match absolute.to_str() {
        Some(text) if cfg!(windows) && is_long && !text.starts_with(VERBATIM) => {
            match text.strip_prefix(SHARE) {
                Some(share) => format!("{VERBATIM_SHARE}{share}").into(),
                None => format!("{VERBATIM}{text}").into(),
            }
        }
        _ => absolute,
    }
}
