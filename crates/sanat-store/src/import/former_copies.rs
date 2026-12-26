use super::former_file::FormerFile;
use super::locks::is_locked;
use crate::StoreError;
use crate::claim::Claim;
use crate::files::if_present;
use crate::working_copy::resolved_path;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const ORIGIN_EXTENSION: &str = "origin";
const COPY_EXTENSION: &str = "scribe";
const DAMAGED_EXTENSION: &str = "damaged";

type EntryKey = [u8; 32];

#[derive(Default)]
pub(super) struct FormerCopies {
    copies: Vec<FormerCopy>,
    pub(super) unknown: Vec<PathBuf>,
}

pub(super) struct FormerCopy {
    original: PathBuf,
    pub(super) file: PathBuf,
    published_log: i64,
    changed: Option<SystemTime>,
}

pub(super) struct Log {
    entries: BTreeSet<EntryKey>,
    last: Option<(i64, EntryKey)>,
}

fn is_same(one: &Path, other: &Path) -> bool {
    match cfg!(windows) {
        true => one.to_string_lossy().to_lowercase() == other.to_string_lossy().to_lowercase(),
        false => one == other,
    }
}

fn is_free(file: &Path) -> Result<bool, StoreError> {
    let claim = Claim::on(file)?;
    Ok(claim.is_some() && !is_locked(file)?)
}

impl FormerCopy {
    fn read(origin: &Path, file: PathBuf) -> Result<Option<Self>, StoreError> {
        let text = fs::read(origin)?;
        let Ok(text) = String::from_utf8(text) else {
            return Ok(None);
        };
        let Some((numbers, original)) = text.split_once('\n') else {
            return Ok(None);
        };
        let mut numbers = numbers.split_whitespace();
        let published_log = numbers.next().and_then(|number| number.parse().ok());
        let Some(published_log) = published_log.filter(|_| numbers.count() == 2) else {
            return Ok(None);
        };
        let original = PathBuf::from(original);
        Ok(Some(Self {
            original: resolved_path(&original).unwrap_or(original),
            changed: file.metadata()?.modified().ok(),
            file,
            published_log,
        }))
    }

    pub(super) fn holds_more_than(&self, copy: &Log, original: Option<&Log>) -> bool {
        let Some((end, last)) = &copy.last else {
            return false;
        };
        let is_published = *end == self.published_log;
        !is_published && original.is_none_or(|original| !original.entries.contains(last))
    }
}

impl FormerCopies {
    pub(super) fn read(folder: Option<&Path>) -> Result<Self, StoreError> {
        let mut found = Self::default();
        let Some(folder) = folder else {
            return Ok(found);
        };
        let Some(entries) = if_present(fs::read_dir(folder))? else {
            return Ok(found);
        };
        for entry in entries {
            let file = entry?.path();
            let extension = file.extension().and_then(|extension| extension.to_str());
            if extension == Some(DAMAGED_EXTENSION) {
                found.unknown.push(file);
            } else if extension == Some(COPY_EXTENSION) {
                let origin = file.with_extension(ORIGIN_EXTENSION);
                match FormerCopy::read(&origin, file.clone()) {
                    Ok(Some(copy)) => found.copies.push(copy),
                    Ok(None) | Err(StoreError::Missing) => found.unknown.push(file),
                    Err(error) => return Err(error),
                }
            }
        }
        found.unknown.sort();
        found
            .copies
            .sort_by_key(|copy| std::cmp::Reverse(copy.changed));
        Ok(found)
    }

    pub(super) fn of(&self, original: &Path) -> impl Iterator<Item = &FormerCopy> {
        let copies = self.copies.iter();
        copies.filter(move |copy| is_same(&copy.original, original))
    }

    pub(super) fn chapters_within(&self, project: &Path) -> Vec<PathBuf> {
        let originals = self.copies.iter().map(|copy| &copy.original);
        let inside = originals.filter_map(|original| {
            let mut own = original.components();
            let is_inside = project.components().all(|part| {
                own.next()
                    .is_some_and(|own| is_same(own.as_ref(), part.as_ref()))
            });
            is_inside.then(|| own.as_path().to_owned())
        });
        let mut inside: Vec<PathBuf> = inside.collect();
        inside.sort();
        inside.dedup_by(|one, other| is_same(one, other));
        inside
    }

    pub(super) fn refuse_open(&self, original: &Path) -> Result<(), StoreError> {
        for copy in self.of(original) {
            if !is_free(&copy.file)? {
                return Err(StoreError::InUse);
            }
        }
        Ok(())
    }
}

pub(super) fn read_log(file: &FormerFile) -> Result<Log, StoreError> {
    let query = "SELECT ord, agent, seq, timestamp_ms, operations FROM log ORDER BY ord";
    let entries = file.rows(query, None, |row| {
        let mut digest = Sha256::new();
        for column in 1..5 {
            let value: rusqlite::types::Value = row.get(column)?;
            digest.update(format!("{value:?}"));
        }
        Ok((row.get(0)?, digest.finalize().into()))
    })?;
    Ok(Log {
        last: entries.last().copied(),
        entries: entries.into_iter().map(|(_, entry)| entry).collect(),
    })
}
