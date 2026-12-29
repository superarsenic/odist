use crate::contents::description_of;
use crate::{ImportedPicture, ProjectPath, ProjectPlace, imported_picture};
use odist_core::{Document, Id, StyleSheet};
use odist_interchange::{
    Asset, Assets, ImagePath, ImportError, MAX_ASSET_BYTES, MAX_JSON_BYTES, MAX_MARKDOWN_BYTES,
    MAX_OFFICE_BYTES, Picture, assets_used_by, from_json, from_markdown, from_open_document,
    from_word, is_external, portable_name, with_links,
};
use odist_store::{DOCUMENT_EXTENSION, DocumentStore, StoreError};
use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use thiserror::Error;

const MARKDOWN_EXTENSIONS: [&str; 4] = ["md", "markdown", "mdown", "mkd"];
const WORD_EXTENSIONS: [&str; 3] = ["docx", "docm", "doc"];
const OPEN_DOCUMENT_EXTENSIONS: [&str; 2] = ["odt", "ott"];
const UNNAMED: &str = "Imported";
const LONGEST_NAME: usize = 180;
const NUMBERS: u32 = 10_000;

pub struct ImportedChapter {
    pub chapter: ProjectPath,
    pub store: DocumentStore,
    pub missing_pictures: Vec<String>,
}

#[derive(Debug, Error)]
#[error("“{}” cannot be imported: {problem}", name_of(file))]
pub struct ChapterNotImported {
    pub file: PathBuf,
    pub problem: ImportProblem,
}

#[derive(Debug, Error)]
pub enum ImportProblem {
    #[error("this is not a file")]
    NotAFile,
    #[error("the file cannot be read: {0}")]
    Unreadable(io::Error),
    #[error(transparent)]
    Refused(#[from] ImportError),
    #[error("the new chapter cannot be saved: {0}")]
    NotSaved(#[from] StoreError),
}

struct Content {
    document: Document,
    assets: Assets,
    missing_pictures: Vec<String>,
}

pub fn import_chapter<C>(
    file: &Path,
    project: &Path,
    sheet: &StyleSheet,
    create: C,
) -> Result<ImportedChapter, ChapterNotImported>
where
    C: FnMut(&Path, &Document, &[Asset]) -> Result<DocumentStore, StoreError>,
{
    let imported = read_chapter(file, sheet).and_then(|content| {
        let document = with_new_id(&content.document);
        let assets: Vec<Asset> = content.assets.into_values().collect();
        let name = chapter_name(file);
        let (chapter, store) = create_at_free_name(project, &name, &document, &assets, create)?;
        Ok(ImportedChapter {
            chapter,
            store,
            missing_pictures: content.missing_pictures,
        })
    });
    imported.map_err(|problem| ChapterNotImported {
        file: file.to_owned(),
        problem,
    })
}

fn read_chapter(file: &Path, sheet: &StyleSheet) -> Result<Content, ImportProblem> {
    if has_extension(file, &MARKDOWN_EXTENSIONS) {
        read_markdown(file)
    } else if has_extension(file, &WORD_EXTENSIONS) {
        read_office(file, sheet, false)
    } else if has_extension(file, &OPEN_DOCUMENT_EXTENSIONS) {
        read_office(file, sheet, true)
    } else {
        read_json(file)
    }
}

fn with_new_id(document: &Document) -> Document {
    let new = Id::generate();
    let is_own = |place: &ProjectPlace| place.document == document.id();
    let moved = with_links(document, |address| {
        let place = ProjectPlace::of_link(address).filter(is_own)?;
        let place = ProjectPlace {
            document: new,
            ..place
        };
        Some(place.to_string())
    });
    moved.with_id(new)
}

pub(crate) fn has_extension(file: &Path, known: &[&str]) -> bool {
    let extension = file.extension().unwrap_or_default();
    known
        .iter()
        .any(|known| extension.eq_ignore_ascii_case(known))
}

fn read_office(
    file: &Path,
    sheet: &StyleSheet,
    is_open_document: bool,
) -> Result<Content, ImportProblem> {
    let bytes = read_at_most(file, MAX_OFFICE_BYTES)?;
    let mut assets = Assets::new();
    let mut keep = |bytes: &[u8]| {
        let imported = imported_picture(bytes)?;
        assets.insert(imported.picture.asset.clone(), imported.asset);
        Some(imported.picture)
    };
    let link_to = |document, paragraph| {
        let paragraph = Some(paragraph);
        ProjectPlace {
            document,
            paragraph,
        }
        .to_string()
    };
    let read = if is_open_document {
        from_open_document(&bytes, sheet, &mut keep, link_to)?
    } else {
        from_word(&bytes, sheet, &mut keep, link_to)?
    };
    let used = assets_used_by(&read.document);
    assets.retain(|asset, _| used.contains(asset.as_str()));
    Ok(Content {
        document: read.document,
        assets,
        missing_pictures: read.missing_pictures,
    })
}

fn read_json(file: &Path) -> Result<Content, ImportProblem> {
    let read = from_json(&read_at_most(file, MAX_JSON_BYTES)?)?;
    let (document, mut assets) = (read.document, read.assets);
    let used = assets_used_by(&document);
    let missing = used.iter().filter(|asset| !assets.contains_key(**asset));
    let missing_pictures = missing
        .map(|asset| description_of(&document, asset))
        .collect();
    assets.retain(|asset, _| used.contains(asset.as_str()));
    Ok(Content {
        document,
        assets,
        missing_pictures,
    })
}

fn read_markdown(file: &Path) -> Result<Content, ImportProblem> {
    let markdown = read_at_most(file, MAX_MARKDOWN_BYTES)?;
    let mut beside = PicturesBeside::of(file);
    let read = from_markdown(&markdown, &mut |path| beside.find(path))?;
    let mut missing_pictures: Vec<String> = Vec::new();
    for address in read.missing_images {
        if !is_external(&address) && !missing_pictures.contains(&address) {
            missing_pictures.push(address);
        }
    }
    Ok(Content {
        document: read.document,
        assets: beside.assets,
        missing_pictures,
    })
}

struct PicturesBeside {
    folder: Option<PathBuf>,
    found: HashMap<ImagePath, Option<Picture>>,
    assets: Assets,
}

impl PicturesBeside {
    fn of(file: &Path) -> Self {
        let folder = file.parent().unwrap_or(file);
        let is_here = folder.as_os_str().is_empty();
        let folder = if is_here { Path::new(".") } else { folder };
        Self {
            folder: fs::canonicalize(folder).ok(),
            found: HashMap::new(),
            assets: Assets::new(),
        }
    }

    fn find(&mut self, path: &ImagePath) -> Option<Picture> {
        if let Some(known) = self.found.get(path) {
            return known.clone();
        }
        let picture = self.read(path).map(|imported| {
            let id = imported.picture.asset.clone();
            self.assets.insert(id, imported.asset);
            imported.picture
        });
        self.found.insert(path.clone(), picture.clone());
        picture
    }

    fn read(&self, path: &ImagePath) -> Option<ImportedPicture> {
        let folder = self.folder.as_deref()?;
        let mut file = folder.to_owned();
        file.extend(path.as_str().split('/'));
        let file = fs::canonicalize(file).ok()?;
        if !file.starts_with(folder) {
            return None;
        }
        imported_picture(&read_at_most(&file, MAX_ASSET_BYTES).ok()?)
    }
}

pub(crate) fn read_at_most(file: &Path, most: usize) -> Result<Vec<u8>, ImportProblem> {
    let most = u64::try_from(most).unwrap_or(u64::MAX);
    let about = fs::metadata(file).map_err(ImportProblem::Unreadable)?;
    if !about.is_file() {
        return Err(ImportProblem::NotAFile);
    }
    let mut bytes = Vec::new();
    if about.len() <= most {
        let source = File::open(file).map_err(ImportProblem::Unreadable)?;
        let mut source = source.take(most.saturating_add(1));
        source
            .read_to_end(&mut bytes)
            .map_err(ImportProblem::Unreadable)?;
    }
    let is_whole = about.len() <= most && u64::try_from(bytes.len()).is_ok_and(|size| size <= most);
    if is_whole {
        Ok(bytes)
    } else {
        Err(ImportError::TooLarge.into())
    }
}

fn name_of(file: &Path) -> String {
    let name = file.file_name().unwrap_or(file.as_os_str());
    name.to_string_lossy().into_owned()
}

pub(crate) fn chapter_name(file: &Path) -> String {
    let stem = file.file_stem().map(OsStr::to_string_lossy);
    let stem = stem.unwrap_or_default();
    let name = stem.trim_start_matches(['.', ' ']).trim_end();
    if name.is_empty() {
        return UNNAMED.to_owned();
    }
    let mut end = name.len().min(LONGEST_NAME);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    portable_name(name.get(..end).unwrap_or(name))
}

fn create_at_free_name<C>(
    project: &Path,
    name: &str,
    document: &Document,
    assets: &[Asset],
    mut create: C,
) -> Result<(ProjectPath, DocumentStore), StoreError>
where
    C: FnMut(&Path, &Document, &[Asset]) -> Result<DocumentStore, StoreError>,
{
    for number in 1..=NUMBERS {
        let file = match number {
            1 => format!("{name}.{DOCUMENT_EXTENSION}"),
            number => format!("{name} {number}.{DOCUMENT_EXTENSION}"),
        };
        let chapter = ProjectPath::new(&file).ok_or(StoreError::Missing)?;
        let path = chapter.inside(project);
        if is_taken(&path) {
            continue;
        }
        match create(&path, document, assets) {
            Ok(store) => return Ok((chapter, store)),
            Err(StoreError::AlreadyExists) if is_taken(&path) => {}
            Err(error) => return Err(error),
        }
    }
    Err(StoreError::AlreadyExists)
}

fn is_taken(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}
