use crate::details::Details;
use crate::document::Document;
use crate::error::PdfError;
use crate::fonts::DrawnFont;
use crate::saving::{check_target, replace};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use thiserror::Error;

#[derive(Clone, Debug, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    Pages(usize),
    Assembling,
    Saving,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filled {
    Partly,
    Completely,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exported {
    pub pages: usize,
    pub size: usize,
    pub drawn_fonts: Vec<DrawnFont>,
}

#[derive(Debug, Error)]
pub enum ExportError {
    #[error("the export was cancelled")]
    Cancelled,
    #[error(transparent)]
    Pdf(#[from] PdfError),
    #[error("{} is open in another program", file.display())]
    InUse { file: PathBuf },
    #[error("{} cannot be written: {error}", file.display())]
    File { file: PathBuf, error: io::Error },
}

pub fn export<E: From<ExportError>>(
    file: &Path,
    details: &Details,
    cancel: &Cancel,
    mut progress: impl FnMut(Progress),
    mut fill: impl FnMut(&mut Document) -> Result<Filled, E>,
) -> Result<Exported, E> {
    let unwritable = |error: io::Error| {
        let file = file.to_owned();
        match error.kind() {
            ErrorKind::ResourceBusy => ExportError::InUse { file },
            _ => ExportError::File { file, error },
        }
    };
    let go_on = || match cancel.is_cancelled() {
        true => Err(ExportError::Cancelled),
        false => Ok(()),
    };
    check_target(file).map_err(unwritable)?;
    let mut document = Document::new(details);
    let mut filled = Filled::Partly;
    while filled == Filled::Partly {
        go_on()?;
        let before = document.page_count();
        filled = fill(&mut document)?;
        if document.page_count() > before {
            progress(Progress::Pages(document.page_count()));
        }
    }
    go_on()?;
    progress(Progress::Assembling);
    let pages = document.page_count();
    let finished = document.finish().map_err(ExportError::from)?;
    go_on()?;
    progress(Progress::Saving);
    let is_saved = replace(file, &finished.bytes, || cancel.is_cancelled());
    if !is_saved.map_err(unwritable)? {
        return Err(ExportError::Cancelled.into());
    }
    Ok(Exported {
        pages,
        size: finished.bytes.len(),
        drawn_fonts: finished.drawn_fonts,
    })
}
