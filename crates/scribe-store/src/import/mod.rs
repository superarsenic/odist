mod element;
#[cfg(test)]
mod faults;
mod former_file;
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

pub use left_out::LeftOut;
pub use project::{ImportedProject, import_project};

use crate::claim::Claim;
use crate::document_store::{DocumentStore, NewFile};
use crate::files::if_present;
use crate::{Asset, StoreError};
use former_file::FormerFile;
use reading::{FormerDocument, read_document};
use scribe_core::{Document, Id};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

const FOLDER_PREFIX: &str = "import-";
const LONGEST_IMPORT: Duration = Duration::from_secs(86_400);

pub struct FormerImport {
    pub document: Document,
    pub assets: Vec<Asset>,
    pub left_out: Vec<LeftOut>,
}

struct PrivateFolder(PathBuf);

impl PrivateFolder {
    fn within(work_folder: &Path) -> io::Result<Self> {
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

pub fn import_document(
    from: &Path,
    to: &Path,
    work_folder: &Path,
) -> Result<Vec<LeftOut>, StoreError> {
    if if_present(to.metadata())?.is_some_and(|file| file.len() > 0) {
        return Err(StoreError::AlreadyExists);
    }
    let (former, left_out) = read(from, work_folder)?;
    let file = NewFile {
        document: &former.document,
        created_ms: former.created_ms,
        assets: &former.assets,
        settings: &former.settings,
    };
    DocumentStore::create_with(to, &file)?.close()?;
    Ok(left_out)
}
