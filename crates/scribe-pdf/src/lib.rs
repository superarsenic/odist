#![forbid(unsafe_code)]

mod details;
mod document;
mod drawing;
mod error;
mod fonts;
mod outline;
mod page;
mod panics;
mod pattern;
mod pictures;
mod print_colors;
mod readings;
mod text;

pub use details::{Date, Details};
pub use document::{Compression, Document, Finished};
pub use error::PdfError;
pub use fonts::{DrawnFont, WhyDrawn};
pub use outline::Bookmark;
pub use page::{Link, LinkTarget, Page, PageSize, Photo, Place};
pub use print_colors::{PRINTED_LINES, PRINTED_PAGE, PRINTED_TEXT};
