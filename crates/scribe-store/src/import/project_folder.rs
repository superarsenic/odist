use crate::StoreError;
use crate::files::with_suffix;
use crate::project_file::PROJECT_FILE_NAME;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

const DOCUMENT_EXTENSION: &str = "scribe";
const SIDECARS: [&str; 3] = ["-wal", "-shm", "-journal"];

#[derive(Default)]
pub(super) struct FormerFolder {
    pub(super) folders: Vec<PathBuf>,
    pub(super) chapters: Vec<PathBuf>,
    pub(super) only_in_copies: Vec<PathBuf>,
    pub(super) other_files: Vec<PathBuf>,
    pub(super) links: Vec<PathBuf>,
    pub(super) unreadable_folders: Vec<(PathBuf, StoreError)>,
    pub(super) has_project_file: bool,
}

fn is_hidden(name: &OsString) -> bool {
    name.to_string_lossy().starts_with('.')
}

fn is_chapter(path: &Path) -> bool {
    let extension = path.extension().and_then(|extension| extension.to_str());
    extension.is_some_and(|extension| extension.eq_ignore_ascii_case(DOCUMENT_EXTENSION))
}

impl FormerFolder {
    pub(super) fn read(root: &Path) -> Result<Self, StoreError> {
        let mut found = Self::default();
        let mut waiting = vec![PathBuf::new()];
        while let Some(folder) = waiting.pop() {
            match found.read_folder(root, &folder) {
                Ok(inside) => waiting.extend(inside),
                Err(error) if folder.as_os_str().is_empty() => return Err(error.into()),
                Err(error) => found.unreadable_folders.push((folder, error.into())),
            }
        }
        found.forget_sidecars();
        for list in [
            &mut found.folders,
            &mut found.chapters,
            &mut found.other_files,
            &mut found.links,
        ] {
            list.sort();
        }
        Ok(found)
    }

    pub(super) fn add_unpublished(&mut self, root: &Path, originals: Vec<PathBuf>) {
        let missing = originals.into_iter();
        let missing = missing.filter(|original| {
            let is_there = root.join(original).symlink_metadata().is_ok();
            is_chapter(original) && !is_there
        });
        self.only_in_copies = missing.collect();
    }

    fn read_folder(&mut self, root: &Path, folder: &Path) -> std::io::Result<Vec<PathBuf>> {
        let mut inside = Vec::new();
        for entry in fs::read_dir(root.join(folder))? {
            let entry = entry?;
            let name = entry.file_name();
            let path = folder.join(&name);
            let kind = entry.file_type()?;
            if kind.is_symlink() {
                self.links.push(path);
            } else if is_hidden(&name) {
                self.other_files.push(path);
            } else if kind.is_dir() {
                self.folders.push(path.clone());
                inside.push(path);
            } else if path == Path::new(PROJECT_FILE_NAME) {
                self.has_project_file = true;
            } else if kind.is_file() && is_chapter(&path) {
                self.chapters.push(path);
            } else {
                self.other_files.push(path);
            }
        }
        Ok(inside)
    }

    fn forget_sidecars(&mut self) {
        let project = self
            .has_project_file
            .then(|| PathBuf::from(PROJECT_FILE_NAME));
        let ours = self.chapters.iter().chain(&project);
        let sidecars: std::collections::HashSet<PathBuf> = ours
            .flat_map(|path| SIDECARS.map(|suffix| with_suffix(path, suffix)))
            .collect();
        self.other_files.retain(|file| !sidecars.contains(file));
    }
}
