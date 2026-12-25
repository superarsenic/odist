mod element;
#[cfg(test)]
mod faults;
mod former_copies;
pub(crate) mod former_file;
mod journal;
mod left_out;
mod locks;
mod marks;
mod project;
mod project_folder;
mod reading;
mod row;
mod settings;
mod tree;
mod versions;

pub use left_out::LeftOut;
pub use project::{ImportedProject, import_project};

use crate::claim::Claim;
use crate::document_store::{DocumentStore, NewFile};
use crate::files::{free_name_of_kind, if_present};
use crate::working_copy::{CONFLICT, resolved_path};
use crate::{Asset, StoreError};
use former_copies::FormerCopies;
use former_file::FormerFile;
use reading::{FormerDocument, read_document};
use scribe_core::{Document, Id};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;
use versions::{Version, Versions, versions_of};

const FOLDER_PREFIX: &str = "import-";
const LONGEST_IMPORT: Duration = Duration::from_secs(86_400);

pub struct FormerImport {
    pub document: Document,
    pub assets: Vec<Asset>,
    pub left_out: Vec<LeftOut>,
}

pub(crate) struct PrivateFolder(pub(crate) PathBuf);

impl PrivateFolder {
    pub(crate) fn within(work_folder: &Path) -> io::Result<Self> {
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
        let is_import = entry
            .file_name()
            .to_string_lossy()
            .starts_with(FOLDER_PREFIX);
        let age = entry.metadata().and_then(|folder| folder.modified()).ok();
        let age = age.and_then(|time| time.elapsed().ok());
        if is_import && age.is_some_and(|age| age > LONGEST_IMPORT) {
            fs::remove_dir_all(entry.path()).ok();
        }
    }
    Ok(())
}

fn read_with<T>(
    path: &Path,
    work_folder: &Path,
    read: impl Fn(&FormerFile) -> Result<(T, Vec<LeftOut>), StoreError>,
) -> Result<(T, Vec<LeftOut>), StoreError> {
    let _claim = Claim::on(path)?.ok_or(StoreError::InUse)?;
    let folder = PrivateFolder::within(work_folder)?;
    let read = |with_journal| read(&FormerFile::open(path, &folder.0, with_journal)?);
    match read(true) {
        Err(error @ (StoreError::Unreadable(_) | StoreError::NotAScribeFile))
            if journal::may_be_set_aside(path) =>
        {
            let (found, mut left_out) = read(false).map_err(|_| error)?;
            left_out.push(LeftOut::Journal);
            Ok((found, left_out))
        }
        read => read,
    }
}

fn read(path: &Path, work_folder: &Path) -> Result<(FormerDocument, Vec<LeftOut>), StoreError> {
    read_with(path, work_folder, read_document)
}

pub fn read_former_document(path: &Path, work_folder: &Path) -> Result<FormerImport, StoreError> {
    let (former, left_out) = read(path, work_folder)?;
    Ok(FormerImport {
        document: former.document,
        assets: former.assets,
        left_out,
    })
}

#[derive(Debug, PartialEq, Eq)]
pub struct LaterText {
    pub chapter: PathBuf,
    pub older_versions: Vec<(PathBuf, Vec<LeftOut>)>,
    pub original_problem: Option<StoreError>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ImportedDocument {
    pub left_out: Vec<LeftOut>,
    pub later_text: Option<LaterText>,
    pub copy_problems: Vec<StoreError>,
    pub unknown_copies: Vec<PathBuf>,
}

fn write(former: &FormerDocument, document: &Document, to: &Path) -> Result<(), StoreError> {
    let file = NewFile {
        document,
        created_ms: former.created_ms,
        assets: &former.assets,
        settings: &former.settings,
        log: &[],
    };
    DocumentStore::create_with(to, &file)?.close()?;
    Ok(())
}

fn write_older(version: &Version, beside: &Path) -> Result<PathBuf, StoreError> {
    let to = free_name_of_kind(beside, CONFLICT);
    let document = version.former.document.with_id(Id::generate());
    write(&version.former, &document, &to)?;
    Ok(to)
}

fn write_versions(versions: &Versions, to: &Path) -> Result<Vec<PathBuf>, StoreError> {
    let mut written = Vec::new();
    let older = versions.older.iter().try_for_each(|version| {
        written.push(write_older(version, to)?);
        Ok(())
    });
    let newest = &versions.newest.former;
    match older.and_then(|()| write(newest, &newest.document, to)) {
        Ok(()) => Ok(written),
        Err(error) => {
            for file in written {
                fs::remove_file(file).ok();
            }
            Err(error)
        }
    }
}

pub(crate) fn check_that_nothing_is_there(to: &Path) -> Result<(), StoreError> {
    match if_present(to.metadata())? {
        Some(file) if file.len() > 0 => Err(StoreError::AlreadyExists),
        _ => Ok(()),
    }
}

pub fn import_document(
    from: &Path,
    to: &Path,
    work_folder: &Path,
    former_copies: Option<&Path>,
) -> Result<ImportedDocument, StoreError> {
    check_that_nothing_is_there(to)?;
    let copies = FormerCopies::read(former_copies)?;
    let mut versions = versions_of(&resolved_path(from)?, work_folder, &copies)?;
    let written = write_versions(&versions, to)?;
    let older = versions.older.into_iter().map(|version| version.left_out);
    let later_text = versions.is_from_copy.then(|| LaterText {
        chapter: to.to_owned(),
        older_versions: written.into_iter().zip(older).collect(),
        original_problem: versions.original_problem.take(),
    });
    Ok(ImportedDocument {
        left_out: versions.newest.left_out,
        later_text,
        copy_problems: versions.copy_problems,
        unknown_copies: copies.unknown,
    })
}
