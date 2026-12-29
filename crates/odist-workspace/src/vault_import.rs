use crate::chapter_import::{chapter_name, has_extension, read_at_most};
use crate::vault_files::VaultFiles;
use crate::vault_report::report_of;
use crate::{Cancel, ProjectPath, ProjectPlace, imported_picture};
use odist_core::{Document, Id, Node};
use odist_interchange::{
    Asset, LeftOut, MAX_ASSET_BYTES, MAX_MARKDOWN_BYTES, Picture, Vault, VaultNote, assets_used_by,
    from_vault_note, portable_name, with_links, without_links,
};
use odist_store::{DOCUMENT_EXTENSION, DocumentStore, StoreError};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use thiserror::Error;

pub(crate) const NOTE_EXTENSIONS: [&str; 1] = ["md"];
const NOTE_SCHEME: &str = "vault:";
const SETTINGS: &str = ".obsidian/app.json";
const STRICT_LINES: &str = "strictLineBreaks";
const REPORT: &str = "Import report";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VaultStep {
    Reading { done: usize, total: usize },
    Writing { done: usize, total: usize },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportedVault {
    pub chapters: usize,
    pub report: Option<ProjectPath>,
}

#[derive(Debug, Error)]
pub enum VaultProblem {
    #[error("the folder cannot be read: {0}")]
    Unreadable(io::Error),
    #[error("the folder has no notes")]
    NoNotes,
    #[error("the folder contains the place for the new project")]
    HoldsTheProject,
    #[error("a folder with the name of the project exists already")]
    Exists,
    #[error("the import was stopped")]
    Stopped,
    #[error("the project cannot be written: {0}")]
    NotWritten(io::Error),
    #[error("“{name}” cannot be saved: {error}")]
    NotSaved { name: String, error: StoreError },
}

pub(crate) struct ReadNote {
    pub path: String,
    pub document: Id,
    pub left_out: LeftOut,
}

struct Finder<'a> {
    files: &'a VaultFiles,
    folder: &'a str,
    note: usize,
    pictures: &'a mut HashMap<usize, Option<Picture>>,
    sources: &'a mut HashMap<String, usize>,
}

impl Vault for Finder<'_> {
    fn picture(&mut self, address: &str) -> Option<Picture> {
        let address = address.split('#').next().unwrap_or(address);
        let file = self.files.find(address, self.folder)?;
        if self.files.is_note(file) {
            return None;
        }
        if let Some(known) = self.pictures.get(&file) {
            return known.clone();
        }
        let read = picture_in(self.files, file).map(|(picture, _)| picture);
        if let Some(picture) = &read {
            self.sources.insert(picture.asset.clone(), file);
        }
        self.pictures.insert(file, read.clone());
        read
    }

    fn note(&mut self, address: &str) -> Option<Arc<str>> {
        let (name, place) = address.split_once('#').unwrap_or((address, ""));
        let note = if name.is_empty() {
            (!place.is_empty()).then_some(self.note)
        } else {
            self.files.find(name, self.folder)
        };
        let note = note.filter(|note| self.files.is_note(*note))?;
        Some(format!("{NOTE_SCHEME}{note}#{place}").into())
    }
}

fn picture_in(files: &VaultFiles, file: usize) -> Option<(Picture, Asset)> {
    let bytes = read_at_most(&files.place_of(file)?, MAX_ASSET_BYTES).ok()?;
    let imported = imported_picture(&bytes)?;
    Some((imported.picture, imported.asset))
}

struct Staging {
    folder: PathBuf,
    is_finished: bool,
}

impl Staging {
    fn beside(project: &Path) -> Result<Self, VaultProblem> {
        let parent = project.parent().unwrap_or(project);
        fs::create_dir_all(parent).map_err(VaultProblem::NotWritten)?;
        let folder = parent.join(format!(".importing-{}", Id::generate()));
        fs::create_dir(&folder).map_err(VaultProblem::NotWritten)?;
        Ok(Self {
            folder,
            is_finished: false,
        })
    }

    fn finish(mut self, project: &Path) -> Result<(), VaultProblem> {
        if project.symlink_metadata().is_ok() {
            return Err(VaultProblem::Exists);
        }
        fs::rename(&self.folder, project).map_err(VaultProblem::NotWritten)?;
        self.is_finished = true;
        Ok(())
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        if !self.is_finished
            && let Err(error) = fs::remove_dir_all(&self.folder)
        {
            eprintln!("{} cannot be removed: {error}", self.folder.display());
        }
    }
}

pub fn import_vault<C>(
    vault: &Path,
    project: &Path,
    mut create: C,
    cancel: &Cancel,
    tell: &dyn Fn(VaultStep),
) -> Result<ImportedVault, VaultProblem>
where
    C: FnMut(&Path, &Document, &[Asset]) -> Result<DocumentStore, StoreError>,
{
    let vault = fs::canonicalize(vault).map_err(VaultProblem::Unreadable)?;
    if project.symlink_metadata().is_ok() {
        return Err(VaultProblem::Exists);
    }
    if existing_part(project).is_none_or(|place| place.starts_with(&vault)) {
        return Err(VaultProblem::HoldsTheProject);
    }
    let files = VaultFiles::of(&vault, cancel).map_err(VaultProblem::Unreadable)?;
    let notes: Vec<usize> = files.notes().collect();
    if notes.is_empty() && !cancel.is_cancelled() {
        return Err(VaultProblem::NoNotes);
    }
    let joins_lines = joins_lines(&vault);
    let mut sources = HashMap::new();
    let mut pictures = HashMap::new();
    let mut read: HashMap<usize, VaultNote> = HashMap::new();
    let mut unread = Vec::new();
    let total = notes.len();
    for (done, note) in notes.iter().enumerate() {
        go_on(cancel)?;
        tell(VaultStep::Reading { done, total });
        let mut finder = Finder {
            files: &files,
            folder: files.folder_of(*note),
            note: *note,
            pictures: &mut pictures,
            sources: &mut sources,
        };
        let bytes = files
            .place_of(*note)
            .ok_or_else(|| "the file is missing".to_owned())
            .and_then(|place| {
                read_at_most(&place, MAX_MARKDOWN_BYTES).map_err(|error| error.to_string())
            });
        let text = bytes.and_then(|bytes| {
            from_vault_note(&bytes, &mut finder, joins_lines).map_err(|error| error.to_string())
        });
        match text {
            Ok(text) => {
                read.insert(*note, text);
            }
            Err(problem) => unread.push(format!("{}: {problem}", files.path_of(*note))),
        }
    }
    let staging = Staging::beside(project)?;
    let mut taken = HashSet::new();
    let mut written = Vec::new();
    for (done, note) in notes.iter().enumerate() {
        go_on(cancel)?;
        tell(VaultStep::Writing { done, total });
        let Some(text) = read.get(note) else {
            continue;
        };
        let mut left_out = text.left_out.clone();
        let document = with_places(&text.document, &read, &files, &mut left_out.links);
        let used = assets_used_by(&document);
        let assets: Vec<Asset> = used
            .into_iter()
            .filter_map(|id| picture_in(&files, *sources.get(id)?))
            .map(|(_, asset)| asset)
            .collect();
        let chapter = free_path(files.path_of(*note), &mut taken)?;
        save(&staging.folder, &chapter, &document, &assets, &mut create)?;
        written.push(ReadNote {
            path: files.path_of(*note).to_owned(),
            document: document.id(),
            left_out,
        });
    }
    let shown = pictures.iter().filter(|(_, picture)| picture.is_some());
    let shown: HashSet<usize> = shown.map(|(file, _)| *file).collect();
    let others: BTreeSet<&str> = files
        .others()
        .filter(|file| !shown.contains(file))
        .map(|file| files.path_of(file))
        .collect();
    let others: Vec<&str> = others.into_iter().chain(files.unread()).collect();
    let mut report = None;
    if let Some(told) = report_of(&written, &unread, &others) {
        let chapter = free_path(REPORT, &mut taken)?;
        save(&staging.folder, &chapter, &told, &[], &mut create)?;
        report = Some(chapter);
    }
    go_on(cancel)?;
    staging.finish(project)?;
    Ok(ImportedVault {
        chapters: written.len(),
        report,
    })
}

fn go_on(cancel: &Cancel) -> Result<(), VaultProblem> {
    if cancel.is_cancelled() {
        Err(VaultProblem::Stopped)
    } else {
        Ok(())
    }
}

fn existing_part(project: &Path) -> Option<PathBuf> {
    project
        .ancestors()
        .find_map(|part| fs::canonicalize(part).ok())
}

fn joins_lines(vault: &Path) -> bool {
    let settings = fs::read(vault.join(SETTINGS)).unwrap_or_default();
    let settings: Option<Value> = serde_json::from_slice(&settings).ok();
    let strict = settings.as_ref().and_then(|kept| kept.get(STRICT_LINES));
    strict.and_then(Value::as_bool).unwrap_or(false)
}

fn save<C>(
    folder: &Path,
    chapter: &ProjectPath,
    document: &Document,
    assets: &[Asset],
    create: &mut C,
) -> Result<(), VaultProblem>
where
    C: FnMut(&Path, &Document, &[Asset]) -> Result<DocumentStore, StoreError>,
{
    let file = chapter.inside(folder);
    fs::create_dir_all(file.parent().unwrap_or(folder)).map_err(VaultProblem::NotWritten)?;
    let saved = create(&file, document, assets).and_then(|store| store.close().map(drop));
    saved.map_err(|error| VaultProblem::NotSaved {
        name: chapter.title().to_owned(),
        error,
    })
}

fn free_path(path: &str, taken: &mut HashSet<String>) -> Result<ProjectPath, VaultProblem> {
    let (folder, file) = path.rsplit_once('/').unwrap_or(("", path));
    let folders = folder.split('/').filter(|part| !part.is_empty());
    let mut folder: String = folders.map(|part| portable_name(part) + "/").collect();
    let name = chapter_name(Path::new(
        &if has_extension(Path::new(file), &NOTE_EXTENSIONS) {
            file.to_owned()
        } else {
            format!("{file}.md")
        },
    ));
    let numbered = (2_u64..).map(|number| format!("{name} {number}"));
    let mut names = std::iter::once(name.clone()).chain(numbered);
    let free = names.find(|name| taken.insert(format!("{folder}{name}").to_lowercase()));
    folder += &free.unwrap_or(name);
    let file = format!("{folder}.{DOCUMENT_EXTENSION}");
    ProjectPath::new(&file)
        .ok_or_else(|| VaultProblem::NotWritten(io::ErrorKind::InvalidFilename.into()))
}

fn with_places(
    document: &Document,
    notes: &HashMap<usize, VaultNote>,
    files: &VaultFiles,
    lost: &mut Vec<String>,
) -> Document {
    let missing = RefCell::new(BTreeSet::new());
    let place_of = |address: &str| {
        let (file, place) = address.strip_prefix(NOTE_SCHEME)?.split_once('#')?;
        let file = file.parse().ok()?;
        let path = files.path_of(file);
        let path = path.get(..path.len().saturating_sub(3)).unwrap_or(path);
        let Some(note) = notes.get(&file) else {
            missing.borrow_mut().insert(path.to_owned());
            return None;
        };
        let paragraph = place_in(note, place);
        if paragraph.is_none() && !place.is_empty() {
            missing.borrow_mut().insert(format!("{path}#{place}"));
        }
        let place = ProjectPlace {
            document: note.document.id(),
            paragraph,
        };
        Some(place.to_string())
    };
    let linked = with_links(document, place_of);
    lost.extend(missing.into_inner());
    without_links(&linked, |address| address.starts_with(NOTE_SCHEME))
}

fn place_in(note: &VaultNote, place: &str) -> Option<Id> {
    if let Some(name) = place
        .rsplit('#')
        .next()
        .and_then(|last| last.strip_prefix('^'))
    {
        return note.places.get(name).copied();
    }
    let headings = note.document.blocks();
    let mut headings = headings.filter(|block| block.style.heading_level() > 0);
    let mut found = None;
    for wanted in place.split('#').map(compared) {
        if wanted.is_empty() {
            continue;
        }
        let text = |node: &&Arc<Node>| node.text().map(|text| compared(text.as_str()));
        found = headings.find(|node| text(node).as_ref() == Some(&wanted));
        found?;
    }
    found.map(|node| node.id)
}

fn compared(heading: &str) -> String {
    let letters = heading.chars().flat_map(char::to_lowercase);
    let letters: String = letters
        .map(|letter| {
            if letter.is_alphanumeric() {
                letter
            } else {
                ' '
            }
        })
        .collect();
    letters.split_whitespace().collect::<Vec<_>>().join(" ")
}
