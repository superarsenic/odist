use crate::StoreError;
use crate::database::Database;
use crate::files::{self, Reserved, reserve};
use crate::sidecars::{has_journal, journal_of};
use std::fs;
use std::path::{Path, PathBuf};

pub const DOCUMENT_EXTENSION: &str = "sana";
pub const FORMER_DOCUMENT_EXTENSION: &str = "scribe";
const DOCUMENT_EXTENSIONS: [&str; 2] = [DOCUMENT_EXTENSION, FORMER_DOCUMENT_EXTENSION];

pub fn is_document_name(path: &Path) -> bool {
    let extension = path.extension().and_then(|extension| extension.to_str());
    extension.is_some_and(|extension| {
        let mut known = DOCUMENT_EXTENSIONS.iter();
        known.any(|known| extension.eq_ignore_ascii_case(known))
    })
}

pub fn without_document_ending(name: &str) -> &str {
    if !is_document_name(Path::new(name)) {
        return name;
    }
    name.rsplit_once('.').map_or(name, |(name, _)| name)
}

pub fn documents_named_like(path: &Path) -> Vec<PathBuf> {
    let twins = DOCUMENT_EXTENSIONS.map(|extension| path.with_extension(extension));
    let is_there = |path: &PathBuf| path.symlink_metadata().is_ok();
    twins.into_iter().filter(is_there).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum EntryKind {
    Folder,
    Document,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderEntry {
    pub kind: EntryKind,
    pub name: String,
    pub path: PathBuf,
}

fn entry_at(path: PathBuf) -> Option<FolderEntry> {
    let full_name = path.file_name()?.to_string_lossy().into_owned();
    if full_name.starts_with('.') {
        return None;
    }
    if path.is_dir() {
        return Some(FolderEntry {
            kind: EntryKind::Folder,
            name: full_name,
            path,
        });
    }
    let is_document = is_document_name(&path) && path.is_file();
    let name = path.file_stem()?.to_string_lossy().into_owned();
    is_document.then_some(FolderEntry {
        kind: EntryKind::Document,
        name,
        path,
    })
}

pub fn entries_of(folder: &Path) -> Result<Vec<FolderEntry>, StoreError> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(folder)? {
        entries.extend(entry_at(entry?.path()));
    }
    entries.sort_by_cached_key(|entry| (entry.kind, entry.name.to_lowercase(), entry.name.clone()));
    Ok(entries)
}

fn is_same_file(one: &Path, other: &Path) -> bool {
    match (one.canonicalize(), other.canonicalize()) {
        (Ok(one), Ok(other)) => one == other,
        _ => false,
    }
}

pub fn move_document(from: &Path, to: &Path) -> Result<(), StoreError> {
    if !from.is_file() {
        return Err(StoreError::Missing);
    }
    if Database::open(from).err() == Some(StoreError::InUse) {
        return Err(StoreError::InUse);
    }
    if is_same_file(from, to) {
        return move_with_journal(from, to);
    }
    if has_journal(to) {
        return Err(StoreError::AlreadyExists);
    }
    let reserved = reserve(to)?;
    let moved = move_with_journal(from, to);
    if moved.is_err() && matches!(reserved, Reserved::New) {
        fs::remove_file(to).ok();
    }
    moved
}

fn move_with_journal(from: &Path, to: &Path) -> Result<(), StoreError> {
    let has_journal = has_journal(from);
    if has_journal {
        files::rename(&journal_of(from), &journal_of(to))?;
    }
    let moved = files::rename(from, to);
    if moved.is_err() && has_journal {
        files::rename(&journal_of(to), &journal_of(from))?;
    }
    Ok(moved?)
}
