#![forbid(unsafe_code)]

mod details;
mod document;
mod drawing;
mod error;
mod export;
mod fonts;
mod opening;
mod outline;
mod page;
mod panics;
mod pattern;
mod pictures;
mod print_colors;
mod readings;
mod saving;
mod surfaces;
mod tables;
mod tamed;
mod text;

pub use details::{Date, Details};
pub use document::{Compression, Document, Finished};
pub use error::PdfError;
pub use export::{Cancel, ExportError, Exported, Filled, Progress, export};
pub use fonts::{DrawnFont, WhyDrawn};
pub use outline::Bookmark;
pub use page::{Link, LinkTarget, Page, PageSize, Photo, Place};
pub use print_colors::{PRINTED_LINES, PRINTED_PAGE, PRINTED_TEXT};
pub use saving::replace;
