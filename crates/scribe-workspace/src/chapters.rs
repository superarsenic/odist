use crate::ProjectPath;
use scribe_store::{EntryKind, FolderEntry, StoreError, entries_of};
use std::path::Path;

const MOST_FOLDERS: usize = 1000;

pub fn chapters_in(project: &Path) -> Result<Vec<ProjectPath>, StoreError> {
    let mut chapters = Vec::new();
    let mut folders_left = MOST_FOLDERS;
    collect(
        project,
        entries_of(project)?,
        &mut folders_left,
        &mut chapters,
    );
    Ok(chapters)
}

fn collect(
    project: &Path,
    entries: Vec<FolderEntry>,
    folders_left: &mut usize,
    chapters: &mut Vec<ProjectPath>,
) {
    for entry in entries {
        match entry.kind {
            EntryKind::Document => chapters.extend(ProjectPath::of(project, &entry.path)),
            EntryKind::Folder if *folders_left > 0 && !entry.path.is_symlink() => {
                *folders_left -= 1;
                let inside = entries_of(&entry.path).unwrap_or_default();
                collect(project, inside, folders_left, chapters);
            }
            EntryKind::Folder => {}
        }
    }
}
