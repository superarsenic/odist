use crate::ProjectPath;
use crate::gradient::gradient;
use odist_core::{Id, StyleSheet, style::Styles};
use odist_interchange::{Asset, Import, ImportError, from_json};
use odist_store::{
    DOCUMENT_EXTENSION, DocumentStore, PROJECT_FILE_NAME, ProjectFile, SettingsKind, StoreError,
};
use serde_json::{Map, Value};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;
use thiserror::Error;

const KEY_STYLE: &str = "custom:0eb500a3-2304-52a5-bf5c-ec6e7a245863";
const NAME: &str = "Sample project";
const LANGUAGE: &str = "language";
const SAMPLE_LANGUAGE: &str = "en-GB";
const DICTIONARY: &str = "dictionary";
const SAMPLE_WORDS: [&str; 15] = [
    "doc",
    "docx",
    "Esc",
    "Gruvbox",
    "gv",
    "gx",
    "Minimap",
    "Moby",
    "Nord",
    "odt",
    "OneDrive",
    "Solarized",
    "zb",
    "zt",
    "zz",
];
const WORK_FOLDER: &str = ".work";
const GRADIENTS: [(&str, u32, u32); 2] = [("wide-gradient", 1200, 600), ("small-gradient", 96, 96)];
const NUMBERS: u32 = 10_000;
const ATTEMPTS: u32 = 5;
const PAUSE: Duration = Duration::from_millis(40);

struct Chapter {
    name: &'static str,
    id: &'static str,
    content: &'static str,
}

macro_rules! chapters {
    ($($name:literal, $id:literal, $file:literal;)*) => {
        &[$(Chapter {
            name: $name,
            id: $id,
            content: include_str!(concat!("sample/", $file)),
        },)*]
    };
}

const STYLE_SHEET: &str = include_str!("sample/styles.json");
const CHAPTERS: &[Chapter] = chapters! {
    "1 Start here", "125c02c1-ca03-5dc9-b3b1-5a3c05e9231c", "chapter1.json";
    "2 Writing and formatting", "21dbede4-f71b-574e-ac56-2b6f9cf56562", "chapter2.json";
    "3 Lists, quotes and boxes", "81660160-82a8-5e51-8b53-4a5e22759f88", "chapter3.json";
    "4 Tables", "0b69234b-eb80-57b3-b54b-ba274c275b38", "chapter4.json";
    "5 Pictures, links and footnotes", "694e121b-fb0f-5324-a073-d533ae0ff8e1", "chapter5.json";
    "6 Pages and columns", "6b6c4849-b6a9-5316-8790-773f4be8b7c1", "chapter6.json";
    "7 Search, views and settings", "cca6063e-fbb5-571b-8339-886062bd159c", "chapter7.json";
    "8 Import and export", "3d66b2f4-bb71-5de8-9111-27a5f5a0f20b", "chapter8.json";
    "9 Included extensions", "48e5c128-cac7-5476-914a-f37bacb039a0", "chapter9.json";
    "Contents", "7d3f0c52-9b1e-5a64-8c27-2f6f0a4d9e10", "chapter10.json";
};

#[derive(Clone, Copy)]
pub struct Spelling {
    pub key: fn(&str) -> String,
    pub advice: fn(&str) -> String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SampleProject {
    pub folder: PathBuf,
    pub chapters: Vec<ProjectPath>,
}

#[derive(Debug, Error)]
pub enum SampleError {
    #[error("the sample project in this program is damaged: {0}")]
    Damaged(#[from] ImportError),
    #[error("a chapter of the sample project in this program is damaged: {0}")]
    DamagedChapter(serde_json::Error),
    #[error("the styles of the sample project in this program are damaged: {0}")]
    DamagedStyles(#[from] serde_json::Error),
    #[error("a picture of the sample project cannot be drawn")]
    Picture,
    #[error("the sample project cannot be saved: {0}")]
    Store(#[from] StoreError),
    #[error("the sample project cannot be written to {}: {error}", folder.display())]
    Folder { folder: PathBuf, error: io::Error },
}

struct Unfinished(PathBuf);

impl Drop for Unfinished {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn write_sample_project(
    projects: &Path,
    spelling: Spelling,
) -> Result<SampleProject, SampleError> {
    let failed = |error| SampleError::Folder {
        folder: projects.to_owned(),
        error,
    };
    fs::create_dir_all(projects).map_err(failed)?;
    let hidden = projects.join(format!(".odist-sample-{}", Id::generate()));
    fs::create_dir(&hidden).map_err(failed)?;
    let unfinished = Unfinished(hidden);
    let chapters = write_chapters(&unfinished.0, spelling)?;
    write_settings(&unfinished.0)?;
    let folder = move_to_free_name(&unfinished.0, projects).map_err(failed)?;
    Ok(SampleProject { folder, chapters })
}

fn write_chapters(folder: &Path, spelling: Spelling) -> Result<Vec<ProjectPath>, SampleError> {
    let ids: Vec<Id> = CHAPTERS.iter().map(|_| Id::generate()).collect();
    let mut written = Vec::new();
    for (chapter, id) in CHAPTERS.iter().zip(&ids) {
        let mut content = chapter.content.to_owned();
        for (target, new) in CHAPTERS.iter().zip(&ids) {
            content = content.replace(target.id, &new.to_string());
        }
        let content = spelled(&content, spelling).map_err(SampleError::DamagedChapter)?;
        let (content, pictures) = with_pictures(content)?;
        let Import { document, .. } = from_json(content.as_bytes())?;
        let file = format!("{}.{DOCUMENT_EXTENSION}", chapter.name);
        DocumentStore::create(&folder.join(&file), &document.with_id(*id), &pictures)?.close()?;
        written.extend(ProjectPath::new(&file));
    }
    Ok(written)
}

fn with_pictures(mut content: String) -> Result<(String, Vec<Asset>), SampleError> {
    let mut pictures = Vec::new();
    for (name, width, height) in GRADIENTS {
        if content.contains(name) {
            let drawn = gradient(width, height).ok_or(SampleError::Picture)?;
            content = content.replace(name, &drawn.picture.asset);
            pictures.push(drawn.asset);
        }
    }
    Ok((content, pictures))
}

fn spelled(content: &str, spelling: Spelling) -> Result<String, serde_json::Error> {
    let mut content: Value = serde_json::from_str(content)?;
    spell(&mut content, spelling);
    serde_json::to_string(&content)
}

fn spell(value: &mut Value, spelling: Spelling) {
    match value {
        Value::Array(values) => values.iter_mut().for_each(|value| spell(value, spelling)),
        Value::Object(fields) => {
            if let Some((text, runs)) = spelled_text(fields, spelling) {
                fields.insert("text".to_owned(), text.into());
                fields.insert("runs".to_owned(), runs);
            }
            let values = fields.values_mut();
            values.for_each(|value| spell(value, spelling));
        }
        _ => {}
    }
}

fn spelled_text(fields: &Map<String, Value>, spelling: Spelling) -> Option<(String, Value)> {
    let mut letters = fields.get("text")?.as_str()?.chars();
    let mut runs = fields.get("runs")?.as_array()?.clone();
    let mut text = String::new();
    for run in &mut runs {
        let run = run.as_object_mut()?;
        let length = usize::try_from(run.get("length")?.as_u64()?).ok()?;
        let before: String = letters.by_ref().take(length).collect();
        let is_key = run.get("style").and_then(Value::as_str) == Some(KEY_STYLE);
        let after = if is_key {
            (spelling.key)(&before)
        } else {
            (spelling.advice)(&before)
        };
        run.insert("length".to_owned(), after.chars().count().into());
        text += &after;
    }
    text.extend(letters);
    Some((text, runs.into()))
}

fn write_settings(folder: &Path) -> Result<(), SampleError> {
    let styles: Value = serde_json::from_str(STYLE_SHEET)?;
    let styles = StyleSheet::new(Styles::from_json(&styles));
    let mut settings = styles.styles().to_settings();
    settings.insert(LANGUAGE.to_owned(), SAMPLE_LANGUAGE.into());
    settings.insert(DICTIONARY.to_owned(), SAMPLE_WORDS.to_vec().into());
    let work_folder = folder.join(WORK_FOLDER);
    ProjectFile::create(
        &folder.join(PROJECT_FILE_NAME),
        &work_folder,
        &settings,
        SettingsKind::Project,
    )?;
    patiently(|| fs::remove_dir_all(&work_folder)).map_err(|error| SampleError::Folder {
        folder: folder.to_owned(),
        error,
    })
}

fn move_to_free_name(from: &Path, projects: &Path) -> io::Result<PathBuf> {
    for number in 1..=NUMBERS {
        let target = projects.join(match number {
            1 => NAME.to_owned(),
            number => format!("{NAME} {number}"),
        });
        let is_taken = || target.symlink_metadata().is_ok();
        if is_taken() {
            continue;
        }
        match patiently(|| fs::rename(from, &target)) {
            Ok(()) => return Ok(target),
            Err(_) if is_taken() => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

fn patiently(work: impl Fn() -> io::Result<()>) -> io::Result<()> {
    let mut done = work();
    for _ in 1..ATTEMPTS {
        if done.is_ok() {
            break;
        }
        std::thread::sleep(PAUSE);
        done = work();
    }
    done
}
