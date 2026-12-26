use super::former_copies::FormerCopies;
use super::project_folder::FormerFolder;
use super::reading::read_settings;
use super::settings::{ConvertedSettings, converted};
use super::versions::{Versions, versions_of};
use super::{
    LONGEST_IMPORT, LaterText, LeftOut, PrivateFolder, former_file, locks, read_with, write,
    write_older,
};
use crate::StoreError;
use crate::claim::Claim;
use crate::document_store::DocumentStore;
use crate::files;
use crate::project_file::{PROJECT_FILE_NAME, ProjectFile, project_file_in};
use crate::project_text::{ProjectText, SettingsKind};
use crate::schema::{SCHEMA_VERSION, numbers_in_header};
use crate::working_copy::{CONFLICT, resolved_path};
use sanat_core::Id;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const DRAFT_EXTENSION: &str = ".sanat-import";
const RENAMES: u32 = 10;

#[derive(Debug, Default)]
pub struct ImportedProject {
    pub chapters: usize,
    pub incomplete_chapters: Vec<(PathBuf, Vec<LeftOut>)>,
    pub missing_chapters: Vec<(PathBuf, StoreError)>,
    pub later_texts: Vec<LaterText>,
    pub copy_problems: Vec<(PathBuf, StoreError)>,
    pub unknown_copies: Vec<PathBuf>,
    pub unreadable_folders: Vec<(PathBuf, StoreError)>,
    pub left_out_settings: Vec<LeftOut>,
    pub project_file_problem: Option<StoreError>,
    pub former_state: BTreeMap<String, String>,
    pub other_files: Vec<PathBuf>,
    pub links: Vec<PathBuf>,
}

struct Draft(Option<PathBuf>);

impl Draft {
    fn beside(target: &Path) -> Result<(Self, PathBuf), StoreError> {
        let parent = target.parent().ok_or(StoreError::Missing)?;
        remove_forgotten_drafts(parent)?;
        let folder = parent.join(format!(".{}{DRAFT_EXTENSION}", Id::generate()));
        fs::create_dir(&folder)?;
        Ok((Self(Some(folder.clone())), folder))
    }

    fn place(mut self, target: &Path) -> Result<(), StoreError> {
        let folder = self.0.as_ref().ok_or(StoreError::Missing)?;
        for attempt in 1.. {
            if target.symlink_metadata().is_ok() {
                return Err(StoreError::AlreadyExists);
            }
            match files::rename(folder, target) {
                Err(error) if attempt == RENAMES => return Err(error.into()),
                Err(_) => {}
                Ok(()) => break,
            }
        }
        self.0 = None;
        Ok(())
    }
}

impl Drop for Draft {
    fn drop(&mut self) {
        if let Some(folder) = &self.0 {
            fs::remove_dir_all(folder).ok();
        }
    }
}

fn is_draft(name: &str) -> bool {
    let id = name
        .strip_prefix('.')
        .and_then(|name| name.strip_suffix(DRAFT_EXTENSION));
    id.is_some_and(|id| Id::parse(id).is_some())
}

fn remove_forgotten_drafts(parent: &Path) -> Result<(), StoreError> {
    for entry in fs::read_dir(parent)?.flatten() {
        let is_ours = is_draft(&entry.file_name().to_string_lossy());
        let folder = entry.metadata().ok().filter(fs::Metadata::is_dir);
        let time = folder.and_then(|folder| folder.modified().ok());
        let age = time.and_then(|time| time.elapsed().ok());
        if is_ours && age.is_some_and(|age| age > LONGEST_IMPORT) {
            fs::remove_dir_all(entry.path()).ok();
        }
    }
    Ok(())
}

fn refuse_open_files(folder: &Path, chapters: &[PathBuf]) -> Result<(), StoreError> {
    for chapter in chapters {
        let path = folder.join(chapter);
        let is_ours = matches!(Claim::on(&path), Ok(None));
        if is_ours || locks::is_locked(&path).unwrap_or(false) {
            return Err(StoreError::InUse);
        }
    }
    Ok(())
}

struct Import<'a> {
    from: &'a Path,
    draft: PathBuf,
    work_folder: &'a Path,
    copies: &'a FormerCopies,
    waiting: Vec<(PathBuf, Versions)>,
    done: ImportedProject,
}

impl Import<'_> {
    fn chapter(&mut self, chapter: PathBuf) -> Result<(), StoreError> {
        let from = self.from.join(&chapter);
        let private = PrivateFolder::within(self.work_folder)?;
        let new = private.0.join("new.sana");
        let left_out = match self.convert(&chapter, &from, &new, &private.0) {
            Ok(left_out) => left_out,
            Err(error @ (StoreError::InUse | StoreError::DiskFull)) => return Err(error),
            Err(error) => {
                self.done.missing_chapters.push((chapter, error));
                return Ok(());
            }
        };
        files::copy(&new, &self.draft.join(&chapter))?;
        self.done.chapters += 1;
        if !left_out.is_empty() {
            self.done.incomplete_chapters.push((chapter, left_out));
        }
        Ok(())
    }

    fn convert(
        &mut self,
        chapter: &Path,
        from: &Path,
        new: &Path,
        private: &Path,
    ) -> Result<Vec<LeftOut>, StoreError> {
        let version = numbers_in_header(from).map(|(_, version)| version);
        if version == Ok(SCHEMA_VERSION) {
            let _claim = Claim::on(from)?.ok_or(StoreError::InUse)?;
            if self.copies.of(from).next().is_some() {
                let problem = StoreError::NewerFormat(SCHEMA_VERSION);
                self.done.copy_problems.push((chapter.to_owned(), problem));
            }
            let copy = former_file::copy_to(from, private, true)?;
            DocumentStore::open(&copy)?.close()?;
            fs::rename(copy, new)?;
            return Ok(Vec::new());
        }
        let mut versions = versions_of(from, self.work_folder, self.copies)?;
        let newest = &versions.newest.former;
        write(newest, &newest.document, new)?;
        for problem in versions.copy_problems.drain(..) {
            self.done.copy_problems.push((chapter.to_owned(), problem));
        }
        let left_out = std::mem::take(&mut versions.newest.left_out);
        if versions.is_from_copy {
            self.waiting.push((chapter.to_owned(), versions));
        }
        Ok(left_out)
    }

    fn chapter_from_copy(&mut self, chapter: PathBuf) -> Result<(), StoreError> {
        let from = self.from.join(&chapter);
        let versions = versions_of(&from, self.work_folder, self.copies);
        if versions.err() == Some(StoreError::Missing) {
            return Ok(());
        }
        let folder = self.draft.join(&chapter);
        fs::create_dir_all(folder.parent().unwrap_or(&self.draft))?;
        self.chapter(chapter)
    }

    fn older_versions(&mut self) -> Result<(), StoreError> {
        for (chapter, versions) in std::mem::take(&mut self.waiting) {
            let folder = chapter.parent().unwrap_or(Path::new(""));
            let mut older_versions = Vec::new();
            for version in versions.older {
                let private = PrivateFolder::within(self.work_folder)?;
                let written = write_older(&version, &private.0.join("new.sana"))?;
                let to = files::free_name_of_kind(&self.draft.join(&chapter), CONFLICT);
                files::copy(&written, &to)?;
                let name = to.file_name().ok_or(StoreError::Missing)?;
                older_versions.push((folder.join(name), version.left_out));
            }
            self.done.chapters += older_versions.len();
            self.done.later_texts.push(LaterText {
                chapter,
                older_versions,
                original_problem: versions.original_problem,
            });
        }
        Ok(())
    }

    fn former_settings(&self) -> Result<ConvertedSettings, StoreError> {
        let path = project_file_in(self.from);
        match ProjectText::parse(&fs::read(&path)?, SettingsKind::Project) {
            Err(StoreError::OlderFormat(_)) => {
                let (settings, left_out) = read_with(&path, self.work_folder, read_settings)?;
                Ok(converted(settings, left_out))
            }
            Err(error) => Err(error),
            Ok(text) => Ok(ConvertedSettings {
                left_out: text
                    .unreadable_settings()
                    .into_iter()
                    .map(LeftOut::Setting)
                    .collect(),
                settings: text.settings(),
                ..ConvertedSettings::default()
            }),
        }
    }

    fn settings(&mut self, has_project_file: bool) -> Result<(), StoreError> {
        let mut found = ConvertedSettings::default();
        if has_project_file {
            match self.former_settings() {
                Ok(settings) => found = settings,
                Err(error @ (StoreError::InUse | StoreError::DiskFull)) => return Err(error),
                Err(error) => self.done.project_file_problem = Some(error),
            }
        }
        self.done.left_out_settings = found.left_out;
        self.done.former_state = found.state;
        let text = ProjectText::with(&found.settings, SettingsKind::Project)?;
        files::write_and_sync(&self.draft.join(PROJECT_FILE_NAME), &text.to_bytes()?)?;
        Ok(())
    }
}

pub fn import_project(
    from: &Path,
    to: &Path,
    work_folder: &Path,
    former_copies: Option<&Path>,
) -> Result<ImportedProject, StoreError> {
    if to.symlink_metadata().is_ok() {
        return Err(StoreError::AlreadyExists);
    }
    let from = &resolved_path(from)?;
    let to = &resolved_path(to)?;
    if to.starts_with(from) {
        let problem = "the new project would lie inside the old one";
        return Err(StoreError::Unreachable(problem.to_owned()));
    }
    let mut folder = FormerFolder::read(from)?;
    let copies = FormerCopies::read(former_copies)?;
    folder.add_unpublished(from, copies.chapters_within(from));
    if folder.chapters.is_empty() && !folder.has_project_file {
        return Err(StoreError::NotASanatFile);
    }
    refuse_open_files(from, &folder.chapters)?;
    for chapter in folder.chapters.iter().chain(&folder.only_in_copies) {
        copies.refuse_open(&from.join(chapter))?;
    }
    let (guard, draft) = Draft::beside(to)?;
    let mut import = Import {
        from,
        draft,
        work_folder,
        copies: &copies,
        waiting: Vec::new(),
        done: ImportedProject {
            unknown_copies: copies.unknown.clone(),
            unreadable_folders: folder.unreadable_folders,
            other_files: folder.other_files,
            links: folder.links,
            ..ImportedProject::default()
        },
    };
    for inside in &folder.folders {
        fs::create_dir(import.draft.join(inside))?;
    }
    for chapter in folder.chapters {
        import.chapter(chapter)?;
    }
    for chapter in folder.only_in_copies {
        import.chapter_from_copy(chapter)?;
    }
    import.older_versions()?;
    import.settings(folder.has_project_file)?;
    for inside in folder.folders.iter().rev() {
        files::flush_folder(&import.draft.join(inside))?;
    }
    files::flush_folder(&import.draft)?;
    guard.place(to)?;
    ProjectFile::placed(
        &to.join(PROJECT_FILE_NAME),
        work_folder,
        SettingsKind::Project,
    )
    .ok();
    Ok(import.done)
}
