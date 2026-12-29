use crate::contents::CheckedContents;
use crate::listed_chapters::ListedChapters;
use crate::{
    ChapterContents, FileExport, Format, MissingPicture, ProjectPath, as_exported, text_of,
};
use odist_core::StyleSheet;
use odist_interchange::MarkdownChoices;
use std::fs::{self, File};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WrittenFiles {
    pub files: Vec<PathBuf>,
    pub missing_pictures: Vec<MissingPicture>,
}

#[derive(Debug, Error)]
pub enum FileProblem {
    #[error("“{}” cannot be read: {problem}", chapter.title())]
    Chapter {
        chapter: ProjectPath,
        problem: String,
    },
    #[error("{} exists already and was not to be replaced", .0.display())]
    Exists(PathBuf),
    #[error("{} is open in another program", .0.display())]
    InUse(PathBuf),
    #[error("{} cannot be written: {error}", file.display())]
    File { file: PathBuf, error: io::Error },
}

#[derive(Debug, Error)]
#[error("{problem}. {}", told(.written))]
pub struct ExportStopped {
    pub problem: FileProblem,
    pub written: Vec<PathBuf>,
}

fn told(written: &[PathBuf]) -> String {
    if written.is_empty() {
        return "No file was written".to_owned();
    }
    let files: Vec<String> = written
        .iter()
        .map(|file| file.display().to_string())
        .collect();
    format!("These files were written before: {}", files.join(", "))
}

pub fn write_files<R>(
    exports: &[FileExport],
    sheet: &StyleSheet,
    mut read: R,
) -> Result<WrittenFiles, ExportStopped>
where
    R: FnMut(&ProjectPath) -> Result<ChapterContents, String>,
{
    let mut done = WrittenFiles::default();
    let chapters = ListedChapters::read(exports, sheet, &mut read);
    for export in exports {
        if let Err(problem) = write_chapter(export, (sheet, &chapters), &mut read, &mut done) {
            return Err(ExportStopped {
                problem,
                written: done.files,
            });
        }
    }
    Ok(done)
}

fn write_chapter<R>(
    export: &FileExport,
    (sheet, chapters): (&StyleSheet, &ListedChapters),
    read: &mut R,
    done: &mut WrittenFiles,
) -> Result<(), FileProblem>
where
    R: FnMut(&ProjectPath) -> Result<ChapterContents, String>,
{
    if !export.may_replace && export.file.symlink_metadata().is_ok() {
        return Err(FileProblem::Exists(export.file.clone()));
    }
    let contents = read(&export.chapter).map_err(|problem| FileProblem::Chapter {
        chapter: export.chapter.clone(),
        problem,
    })?;
    let CheckedContents { contents, missing } = contents.without_missing_pictures(&export.chapter);
    let document = as_exported(export.format, contents.document, export.with_tags);
    let image_folder = export.image_folder.as_deref();
    let folder = export.file.parent().unwrap_or(Path::new(""));
    make_folder(folder)?;
    if let Some(name) = image_folder.filter(|_| !contents.assets.is_empty()) {
        let folder = folder.join(name);
        make_folder(&folder)?;
        for (id, asset) in &contents.assets {
            let file = folder.join(asset.file_name(id));
            if fs::read(&file).is_ok_and(|bytes| bytes[..] == asset.bytes[..]) {
                continue;
            }
            write(&file, &asset.bytes, false)?;
            done.files.push(file);
        }
    }
    let text = text_of(
        export.format,
        &document,
        sheet,
        &contents.assets,
        image_folder,
        &chapters.listed_in(&document, sheet, &export.file),
        MarkdownChoices {
            with_tags: export.with_tags,
            for_obsidian: export.for_obsidian,
        },
    );
    let not_a_text = || problem_with(&export.file, ErrorKind::InvalidInput.into());
    let text = text.ok_or_else(not_a_text)?;
    write(&export.file, text.as_bytes(), export.may_replace)?;
    done.files.push(export.file.clone());
    if export.format == Format::Json || image_folder.is_some() {
        done.missing_pictures.extend(missing);
    }
    Ok(())
}

fn make_folder(folder: &Path) -> Result<(), FileProblem> {
    fs::create_dir_all(folder).map_err(|error| problem_with(folder, error))
}

fn write(file: &Path, bytes: &[u8], may_replace: bool) -> Result<(), FileProblem> {
    let is_reserved = match File::create_new(file) {
        Ok(_) => true,
        Err(error) if error.kind() == ErrorKind::AlreadyExists && may_replace => false,
        Err(error) => return Err(problem_with(file, error)),
    };
    let written = odist_pdf::replace(file, bytes, || false);
    if written.is_err() && is_reserved {
        let _ = fs::remove_file(file);
    }
    written
        .map(|_| ())
        .map_err(|error| problem_with(file, error))
}

pub(crate) fn problem_with(file: &Path, error: io::Error) -> FileProblem {
    let file = file.to_owned();
    match error.kind() {
        ErrorKind::AlreadyExists => FileProblem::Exists(file),
        ErrorKind::ResourceBusy => FileProblem::InUse(file),
        _ => FileProblem::File { file, error },
    }
}
