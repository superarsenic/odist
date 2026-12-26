use super::former_copies::{FormerCopies, Log, read_log};
use super::former_file::FormerFile;
use super::reading::{FormerDocument, read_document};
use super::{LeftOut, read_with};
use crate::StoreError;
use std::path::Path;

pub(super) struct Version {
    pub(super) former: FormerDocument,
    pub(super) left_out: Vec<LeftOut>,
}

pub(super) struct Versions {
    pub(super) newest: Version,
    pub(super) older: Vec<Version>,
    pub(super) is_from_copy: bool,
    pub(super) original_problem: Option<StoreError>,
    pub(super) copy_problems: Vec<StoreError>,
}

fn read_version(path: &Path, work_folder: &Path) -> Result<(Version, Option<Log>), StoreError> {
    let read = |file: &FormerFile| {
        let (former, left_out) = read_document(file)?;
        Ok(((former, read_log(file).ok()), left_out))
    };
    let ((former, log), left_out) = read_with(path, work_folder, read)?;
    Ok((Version { former, left_out }, log))
}

fn stops_the_import(error: &StoreError) -> bool {
    matches!(error, StoreError::InUse | StoreError::DiskFull)
}

pub(super) fn versions_of(
    path: &Path,
    work_folder: &Path,
    copies: &FormerCopies,
) -> Result<Versions, StoreError> {
    copies.refuse_open(path)?;
    let original = match read_version(path, work_folder) {
        Err(error) if stops_the_import(&error) => return Err(error),
        original => original,
    };
    let is_damaged = original
        .as_ref()
        .is_err_and(|error| *error != StoreError::Missing);
    let mut versions = Vec::new();
    let mut copy_problems = Vec::new();
    for copy in copies.of(path) {
        let (version, log) = match read_version(&copy.file, work_folder) {
            Err(error) if stops_the_import(&error) => return Err(error),
            Err(error) => {
                copy_problems.push(error);
                continue;
            }
            Ok(read) => read,
        };
        let present = original.as_ref().ok().and_then(|(_, log)| log.as_ref());
        let holds_more = log
            .as_ref()
            .is_none_or(|log| copy.holds_more_than(log, present));
        if is_damaged || holds_more {
            versions.push(version);
        } else if version.left_out.contains(&LeftOut::Journal) {
            copy_problems.push(StoreError::Unreadable(LeftOut::Journal.to_string()));
        }
    }
    let is_from_copy = !versions.is_empty();
    let original_problem = match original {
        Ok((version, _)) => {
            versions.push(version);
            None
        }
        Err(StoreError::Missing) if !is_from_copy && !copy_problems.is_empty() => {
            return Err(copy_problems.swap_remove(0));
        }
        Err(error) if !is_from_copy => return Err(error),
        Err(StoreError::Missing) => None,
        Err(error) => Some(error),
    };
    let mut versions = versions.into_iter();
    let newest = versions.next().ok_or(StoreError::Missing)?;
    Ok(Versions {
        newest,
        older: versions.collect(),
        is_from_copy,
        original_problem,
        copy_problems,
    })
}
