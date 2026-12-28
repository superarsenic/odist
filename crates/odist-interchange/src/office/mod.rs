mod book;
mod flow;
mod moment;
mod package;
mod pieces;
mod word;
mod xml;

pub use book::{Book, BookChapter, LinkTarget, PageNumbers};
pub use word::write_word;

use std::io;
use thiserror::Error;
use zip::result::ZipError;

#[derive(Debug, Error)]
pub enum WriteError {
    #[error("the export was cancelled")]
    Cancelled,
    #[error(transparent)]
    File(#[from] io::Error),
}

impl From<ZipError> for WriteError {
    fn from(error: ZipError) -> Self {
        Self::File(error.into())
    }
}
