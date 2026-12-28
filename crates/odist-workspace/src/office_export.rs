use crate::contents::{MissingPicture, description_of};
use crate::file_export::problem_with;
use crate::pictures::drawn_everywhere;
use crate::{
    ChapterContents, FileProblem, OfficeKind, PdfExport, PdfExportError, PdfLook, PdfPlan,
    ProjectPath, ProjectPlace,
};
use odist_core::{NodeKind, StyleSheet};
use odist_interchange::{
    Asset, Assets, Book, BookChapter, LinkTarget, PageNumbers, WriteError, write_open_document,
    write_word,
};
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum OfficeExportError {
    #[error("the export was cancelled")]
    Cancelled,
    #[error(transparent)]
    Pages(#[from] PdfExportError),
    #[error("“{}” cannot be read: {problem}", chapter.title())]
    Chapter {
        chapter: ProjectPath,
        problem: String,
    },
    #[error(transparent)]
    File(#[from] FileProblem),
}

pub struct OfficeLook {
    pub pages: PdfLook,
    pub sheet: StyleSheet,
    pub created_ms: Option<i64>,
}

fn place_of_link(address: &str) -> Option<LinkTarget> {
    let place = ProjectPlace::of_link(address)?;
    Some((place.document, place.paragraph))
}

pub fn export_office<R>(
    (file, kind): (&Path, OfficeKind),
    plan: PdfPlan,
    look: OfficeLook,
    mut read: R,
    cancel: &odist_pdf::Cancel,
) -> Result<Vec<MissingPicture>, OfficeExportError>
where
    R: FnMut(&ProjectPath) -> Result<ChapterContents, String>,
{
    let mut chapters = Vec::new();
    for path in &plan.chapters {
        stop_if_asked(cancel)?;
        let contents = read(path).map_err(|problem| OfficeExportError::Chapter {
            chapter: path.clone(),
            problem,
        })?;
        chapters.push(BookChapter {
            name: path.title().into(),
            document: contents.document,
        });
    }
    let shows_page_numbers = chapters.iter().any(|chapter| {
        let mut blocks = chapter.document.blocks();
        blocks.any(|node| node.kind == NodeKind::Contents && node.shows_page_numbers())
    });
    let setup = look.pages.setup.clone();
    let language = look.pages.language.clone();
    let pages = if shows_page_numbers {
        let accepted = |path: &ProjectPath| {
            let ChapterContents {
                document, assets, ..
            } = read(path)?;
            Ok(ChapterContents::accepted(document, assets))
        };
        PdfExport::new(plan.clone(), look.pages, accepted)
            .pages_of_listed_headings(cancel)?
            .ok_or(OfficeExportError::Cancelled)?
    } else {
        PageNumbers::new()
    };
    let book = Book {
        title: &plan.title,
        project: &plan.project,
        chapters: &chapters,
        sheet: &look.sheet,
        setup,
        language: language.as_deref(),
        created_ms: look.created_ms,
        pages: &pages,
        place_of_link,
    };
    let mut missing = Vec::new();
    let mut open: Option<(usize, Assets)> = None;
    let mut find = |index: usize, id: &str| -> Option<Asset> {
        let path = plan.chapters.get(index)?;
        if open.as_ref().is_none_or(|(known, _)| *known != index) {
            open = Some((index, read(path).ok()?.assets));
        }
        let assets = open.as_ref().map(|(_, assets)| assets);
        let found = assets.and_then(|assets| drawn_everywhere(assets.get(id)?));
        if found.is_none() {
            let document = chapters.get(index).map(|chapter| &chapter.document);
            missing.push(MissingPicture {
                chapter: path.clone(),
                description: document
                    .map(|document| description_of(document, id))
                    .unwrap_or_default(),
                page: None,
            });
        }
        found
    };
    let is_cancelled = || cancel.is_cancelled();
    let written = match kind {
        OfficeKind::Word => write_word(&book, &mut find, &is_cancelled),
        OfficeKind::OpenDocument => write_open_document(&book, &mut find, &is_cancelled),
    };
    let bytes = written.map_err(|error| match error {
        WriteError::Cancelled => OfficeExportError::Cancelled,
        WriteError::File(error) => problem_with(file, error).into(),
    })?;
    let replaced = odist_pdf::replace(file, &bytes, is_cancelled);
    if replaced.map_err(|error| problem_with(file, error))? {
        Ok(missing)
    } else {
        Err(OfficeExportError::Cancelled)
    }
}

fn stop_if_asked(cancel: &odist_pdf::Cancel) -> Result<(), OfficeExportError> {
    if cancel.is_cancelled() {
        Err(OfficeExportError::Cancelled)
    } else {
        Ok(())
    }
}
