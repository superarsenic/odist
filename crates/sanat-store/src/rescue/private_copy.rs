use super::journal;
use crate::StoreError;
use crate::files::{self, if_present, with_suffix};
use rusqlite::config::DbConfig;
use rusqlite::{Connection, OpenFlags};
use sanat_core::Id;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

const FOLDER_PREFIX: &str = "rescue-";
const LONGEST_RESCUE: Duration = Duration::from_secs(86_400);
const JOURNALS: [&str; 2] = ["-wal", "-journal"];
const ATTEMPTS: u32 = 3;
const COPY_NAME: &str = "original";

pub(super) struct PrivateFolder(pub(super) PathBuf);

impl PrivateFolder {
    pub(super) fn within(work_folder: &Path) -> io::Result<Self> {
        fs::create_dir_all(work_folder)?;
        remove_forgotten(work_folder)?;
        let folder = work_folder.join(format!("{FOLDER_PREFIX}{}", Id::generate()));
        fs::create_dir(&folder)?;
        Ok(Self(folder))
    }
}

impl Drop for PrivateFolder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn remove_forgotten(work_folder: &Path) -> io::Result<()> {
    for entry in fs::read_dir(work_folder)? {
        let entry = entry?;
        let name = entry.file_name();
        let is_ours = name.to_string_lossy().starts_with(FOLDER_PREFIX);
        let age = entry.metadata().and_then(|folder| folder.modified()).ok();
        let age = age.and_then(|time| time.elapsed().ok());
        if is_ours && age.is_some_and(|age| age > LONGEST_RESCUE) {
            fs::remove_dir_all(entry.path()).ok();
        }
    }
    Ok(())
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

pub(super) fn copy_to(
    path: &Path,
    folder: &Path,
    with_journal: bool,
) -> Result<PathBuf, StoreError> {
    let copy = folder.join(COPY_NAME);
    for _ in 0..ATTEMPTS {
        if copy_once(path, &copy, with_journal)? {
            return Ok(copy);
        }
    }
    Err(StoreError::InUse)
}

pub(super) fn connect(copy: &Path) -> Result<Connection, StoreError> {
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

pub(super) fn has_unreadable_journal(
    connection: &Connection,
    copy: &Path,
) -> Result<bool, StoreError> {
    let query = "PRAGMA wal_checkpoint(PASSIVE)";
    let pages: i64 = connection.query_row(query, [], |row| row.get(1))?;
    let pages = usize::try_from(pages).unwrap_or_default();
    Ok(journal::holds_more_than(copy, pages)?)
}
