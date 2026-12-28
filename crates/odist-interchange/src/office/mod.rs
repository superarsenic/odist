mod archive;
mod book;
mod flow;
mod moment;
mod package;
mod pieces;
mod tree;
mod word;
mod xml;

pub use book::{Book, BookChapter, LinkTarget, PageNumbers};
pub use word::{KeepPicture, MAX_OFFICE_BYTES, OfficeImport, from_word, write_word};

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
