use crate::contents::description_of;
use crate::{ImportedPicture, ProjectPath, ProjectPlace, imported_picture};
use scribe_core::{Document, Id};
use scribe_interchange::{
    Asset, Assets, ImagePath, ImportError, MAX_ASSET_BYTES, MAX_JSON_BYTES, MAX_MARKDOWN_BYTES,
    Picture, assets_used_by, from_json, from_markdown, is_external, portable_name, with_links,
};
use scribe_store::{DOCUMENT_EXTENSION, DocumentStore, StoreError, documents_named_like};
use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use thiserror::Error;

const MARKDOWN_EXTENSIONS: [&str; 4] = ["md", "markdown", "mdown", "mkd"];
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
    names_its_document: bool,
    missing_pictures: Vec<String>,
}

pub fn import_chapter<C>(
    file: &Path,
    project: &Path,
    create: C,
) -> Result<ImportedChapter, ChapterNotImported>
where
    C: FnMut(&Path, &Document, &[Asset]) -> Result<DocumentStore, StoreError>,
{
    let imported = read_chapter(file).and_then(|content| {
        let document = with_new_id(&content.document, content.names_its_document);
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

fn read_chapter(file: &Path) -> Result<Content, ImportProblem> {
    if is_markdown(file) {
        read_markdown(file)
    } else {
        read_json(file)
    }
}

fn with_new_id(document: &Document, names_its_document: bool) -> Document {
    let new = Id::generate();
    let is_own = |place: &ProjectPlace| {
        let paragraph = place.paragraph.filter(|_| !names_its_document);
        place.document == document.id() || paragraph.is_some_and(|id| document.node(id).is_some())
    };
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

fn is_markdown(file: &Path) -> bool {
    let extension = file.extension().unwrap_or_default();
    let mut known = MARKDOWN_EXTENSIONS.iter();
    known.any(|known| extension.eq_ignore_ascii_case(known))
}

fn read_json(file: &Path) -> Result<Content, ImportProblem> {
    let read = from_json(&read_at_most(file, MAX_JSON_BYTES)?)?;
    let names_its_document = read.names_its_document;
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
        names_its_document,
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
        names_its_document: false,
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

fn read_at_most(file: &Path, most: usize) -> Result<Vec<u8>, ImportProblem> {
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

fn chapter_name(file: &Path) -> String {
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
    !documents_named_like(path).is_empty()
}
