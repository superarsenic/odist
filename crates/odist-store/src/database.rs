use crate::StoreError;
use crate::claim::Claim;
use crate::files::{Reserved, draft_beside, reserve};
use crate::journal_state::{STATE_PAGE, State, random_mark, state_in_file};
use crate::schema::{
    APPLICATION_ID, CHECKED_TABLES, SCHEMA, SCHEMA_VERSION, check_format, check_header,
};
use crate::sidecars::{
    EmptyJournal, expects_a_journal, has_journal, journal_length, place, rollback_is_harmless,
    set_aside,
};
use rusqlite::config::DbConfig;
use rusqlite::{Connection, OpenFlags, Transaction, TransactionBehavior};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::Duration;

const MAIN: &str = "main";
const SOUND: &str = "ok";
const LOCK_TIMEOUT: Duration = Duration::from_millis(250);
const LONGEST_PLAIN_PATH: usize = 200;
const VERBATIM: &str = r"\\?\";
const VERBATIM_SHARE: &str = r"\\?\UNC\";
const SHARE: &str = r"\\";
const WORTH_GIVING_BACK: u64 = 1_000_000;
const LONGEST_JOURNAL: u64 = if cfg!(test) { 200_000 } else { 4_000_000 };

pub(crate) struct Database {
    #[cfg(unix)]
    empty_journal: EmptyJournal,
    connection: Connection,
    #[cfg(not(unix))]
    empty_journal: EmptyJournal,
    path: PathBuf,
    mark_in_file: [u8; 16],
    is_sealed: bool,
    must_settle: bool,
    merge_problem: Option<StoreError>,
    is_read_only: bool,
    was_left_open: bool,
    is_journal_missing: bool,
    _claim: Claim,
}

impl Database {
    pub(crate) fn open(path: &Path) -> Result<Self, StoreError> {
        let path = &reachable(path);
        if path.is_dir() {
            return Err(StoreError::NotAnOdistFile);
        }
        let claim = Claim::on(path)?.ok_or(StoreError::InUse)?;
        check_header(path)?;
        if !rollback_is_harmless(path)? {
            return Err(StoreError::ForeignJournal);
        }
        let in_file = state_in_file(path)?;
        let mut database = Self::connect(path, claim)?;
        database.lock().map_err(|error| match error {
            StoreError::Unreadable(_) | StoreError::NotAnOdistFile if has_journal(path) => {
                StoreError::ForeignJournal
            }
            error => error,
        })?;
        database.check_state(in_file)?;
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
    ) -> Result<(Self, Vec<PathBuf>), StoreError> {
        let path = &reachable(path);
        let reserved = reserve(path)?;
        let draft = draft_beside(path);
        let placed = Self::fill(&draft, fill).and_then(|()| Ok(place(&draft, path)?));
        if placed.is_err() {
            std::fs::remove_file(&draft).ok();
            if matches!(reserved, Reserved::New) {
                std::fs::remove_file(path).ok();
            }
        }
        let set_aside = placed?;
        Ok((Self::open(path)?, set_aside))
    }

    fn fill(
        path: &Path,
        fill: impl FnOnce(&Transaction) -> Result<(), StoreError>,
    ) -> Result<(), StoreError> {
        File::create_new(path)?;
        let claim = Claim::on(path)?.ok_or(StoreError::InUse)?;
        let mut database = Self::connect(path, claim)?;
        let behavior = TransactionBehavior::Immediate;
        let transaction = database.connection.transaction_with_behavior(behavior)?;
        transaction.execute_batch(SCHEMA)?;
        transaction.pragma_update(None, "application_id", APPLICATION_ID)?;
        transaction.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        let state = State {
            base: random_mark(),
            current: random_mark(),
        };
        state.write(&transaction)?;
        fill(&transaction)?;
        Ok(transaction.commit()?)
    }

    fn connect(path: &Path, claim: Claim) -> Result<Self, StoreError> {
        let empty_journal = EmptyJournal::expected_beside(path);
        let was_left_open = !empty_journal.is_expected();
        let is_journal_missing =
            empty_journal.is_expected() && path.metadata()?.len() > 0 && expects_a_journal(path)?;
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let connection = Connection::open_with_flags(path, flags)?;
        distrust_contents(&connection)?;
        connection.busy_timeout(LOCK_TIMEOUT)?;
        let database = Self {
            is_read_only: connection.is_readonly(MAIN)?,
            empty_journal,
            connection,
            path: path.to_owned(),
            mark_in_file: [0; 16],
            is_sealed: false,
            must_settle: has_journal(path),
            merge_problem: None,
            was_left_open,
            is_journal_missing,
            _claim: claim,
        };
        database.set("locking_mode", "EXCLUSIVE")?;
        database.set("synchronous", "FULL")?;
        database.set("wal_autocheckpoint", "0")?;
        database.set("secure_delete", "ON")?;
        Ok(database)
    }

    fn lock(&self) -> Result<(), StoreError> {
        if self.is_read_only {
            self.number("SELECT count(*) FROM sqlite_schema")?;
            return Ok(());
        }
        let locked = self.connection.execute_batch("BEGIN EXCLUSIVE; COMMIT");
        locked.map_err(StoreError::from)
    }

    fn check_state(&mut self, in_file: Option<State>) -> Result<(), StoreError> {
        let state = State::read(&self.connection);
        if !has_journal(&self.path) {
            self.mark_in_file = state?.current;
            return Ok(());
        }
        let query = "SELECT rootpage FROM sqlite_schema WHERE name = 'state'";
        let is_in_place = self.number(query) == Ok(STATE_PAGE);
        let (Some(in_file), Ok(state), true) = (in_file, state, is_in_place) else {
            return Err(StoreError::ForeignJournal);
        };
        if !in_file.journal_fits(state) {
            return Err(StoreError::ForeignJournal);
        }
        self.mark_in_file = state.base;
        self.is_sealed = in_file == state;
        Ok(())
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

    pub(crate) fn is_journal_missing(&self) -> bool {
        self.is_journal_missing
    }

    pub(crate) fn merge_problem(&self) -> Option<&StoreError> {
        self.merge_problem.as_ref()
    }

    pub(crate) fn merge_again(&mut self) -> Result<(), StoreError> {
        let merged = self.settle();
        self.merge_problem = merged.clone().err();
        merged
    }

    pub(crate) fn end_of_log(&self) -> Result<i64, StoreError> {
        let query = "SELECT coalesce(max(ord), 0) FROM log";
        Ok(self.connection.query_row(query, [], |row| row.get(0))?)
    }

    pub(crate) fn write_whole_copy(&mut self, path: &Path) -> Result<(), StoreError> {
        self.write(|transaction| {
            let renamed = State {
                current: random_mark(),
                ..State::read(transaction)?
            };
            Ok(renamed.write(transaction)?)
        })?;
        let path = reachable(path);
        let name = path.to_str();
        let name = name.ok_or_else(|| StoreError::Unreachable("its name".to_owned()))?;
        self.connection.execute("VACUUM INTO ?", [name])?;
        Ok(())
    }

    fn keeps_a_journal(&self) -> Result<bool, StoreError> {
        let mode: String = self
            .connection
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))?;
        Ok(mode == "wal")
    }

    pub(crate) fn write<T>(
        &mut self,
        change: impl FnOnce(&Transaction) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        if self.is_read_only {
            return Err(StoreError::ReadOnly);
        }
        self.empty_journal.keep();
        self.leave_transaction()?;
        if self.must_settle {
            self.merge_again()?;
        }
        if !self.keeps_a_journal()? {
            self.set("journal_mode", "WAL")?;
        }
        let written = self.write_once(change);
        if written.is_err() {
            self.leave_transaction()?;
        } else if journal_length(&self.path) > LONGEST_JOURNAL {
            self.merge_again().ok();
        }
        written
    }

    fn write_once<T>(
        &mut self,
        change: impl FnOnce(&Transaction) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        let behavior = TransactionBehavior::Immediate;
        let transaction = self.connection.transaction_with_behavior(behavior)?;
        let state = State::read(&transaction)?;
        if state.current == self.mark_in_file {
            let started = State {
                base: state.current,
                current: random_mark(),
            };
            started.write(&transaction)?;
        }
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

    pub(crate) fn settle(&mut self) -> Result<(), StoreError> {
        self.must_settle = true;
        self.leave_transaction()?;
        if !self.is_sealed {
            let state = State::read(&self.connection)?;
            let sealed = State {
                base: self.mark_in_file,
                current: random_mark(),
            };
            if state.current != self.mark_in_file {
                sealed.write(&self.connection)?;
            }
            self.is_sealed = true;
        }
        let is_busy = self.number("PRAGMA wal_checkpoint(TRUNCATE)")? != 0;
        if is_busy || has_journal(&self.path) {
            let problem = "its journal could not be merged";
            return Err(StoreError::Unreachable(problem.to_owned()));
        }
        self.mark_in_file = State::read(&self.connection)?.current;
        self.is_sealed = false;
        self.must_settle = false;
        Ok(())
    }

    pub(crate) fn close(mut self) -> Result<(), StoreError> {
        let is_untouched = self.empty_journal.is_expected();
        if self.is_read_only || is_untouched || !self.keeps_a_journal()? {
            return Ok(());
        }
        self.give_back_space().ok();
        self.settle()?;
        self.set("journal_mode", "DELETE")
    }

    fn give_back_space(&self) -> Result<(), StoreError> {
        let size = u64::from(self.number("PRAGMA page_size")?);
        let unused = u64::from(self.number("PRAGMA freelist_count")?);
        let all = u64::from(self.number("PRAGMA page_count")?);
        if unused * size >= WORTH_GIVING_BACK && unused * 4 >= all {
            self.connection.execute_batch("VACUUM")?;
        }
        Ok(())
    }
}

pub(crate) fn distrust_contents(connection: &Connection) -> Result<(), StoreError> {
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
    Ok(())
}

pub fn set_journals_aside(path: &Path) -> Result<Vec<PathBuf>, StoreError> {
    let path = &reachable(path);
    match Database::open(path) {
        Err(StoreError::ForeignJournal) => {}
        opened => return opened.map(|_| Vec::new()),
    }
    let claim = Claim::on(path)?.ok_or(StoreError::InUse)?;
    if !rollback_is_harmless(path)? {
        return Ok(set_aside(path)?);
    }
    let database = Database::connect(path, claim)?;
    if database.lock() == Err(StoreError::InUse) {
        return Err(StoreError::InUse);
    }
    if cfg!(unix) {
        return Ok(set_aside(path)?);
    }
    drop(database);
    Ok(set_aside(path)?)
}

pub(crate) fn reachable(path: &Path) -> PathBuf {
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
