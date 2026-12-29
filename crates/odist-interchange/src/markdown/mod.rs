mod autolink;
mod entities;
mod front_matter;
mod highlights;
mod html;
mod notes;
mod paragraph;
mod reader;
mod vault_note;

use crate::{ImagePath, ImportError, Picture};
use odist_core::Document;
use reader::Reader;

pub use vault_note::{LeftOut, Vault, VaultNote, from_vault_note};

pub const MAX_MARKDOWN_BYTES: usize = 64 * 1024 * 1024;

const BYTE_ORDER_MARK: &str = "\u{FEFF}";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkdownImport {
    pub document: Document,
    pub missing_images: Vec<String>,
}

pub fn from_markdown(
    markdown: &[u8],
    find_image: &mut dyn FnMut(&ImagePath) -> Option<Picture>,
) -> Result<MarkdownImport, ImportError> {
    if markdown.len() > MAX_MARKDOWN_BYTES {
        return Err(ImportError::TooLarge);
    }
    let text = std::str::from_utf8(markdown).map_err(|_| ImportError::NotText)?;
    let text = text.strip_prefix(BYTE_ORDER_MARK).unwrap_or(text);
    let mut reader = Reader::new(find_image);
    let front = front_matter::split(text);
    reader.read(front.rest, 0);
    reader.finish(&front.tags)
}
