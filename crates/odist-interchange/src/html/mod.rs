mod colors;
mod css;
mod line;
mod lists;
mod looks;
mod reader;
mod sheet;
mod style;
mod table;
mod table_grid;
mod tree;

use crate::ImportError;
use crate::budget::Budget;
pub(crate) use looks::{changed, with_marks};
pub use looks::{has_own_look, without_look_of_styles, without_own_look};
use odist_core::Document;
use reader::Reader;
use sheet::Sheet;
pub(crate) use style::{choice_of, language_of};
pub(crate) use table_grid::{Grid, SourceCell};
use tree::Tree;

pub const MAX_HTML_BYTES: usize = 20_000_000;

const CLIPBOARD_HEADER: &str = "Version:";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HtmlImport {
    pub document: Document,
    pub pictures_left_out: usize,
}

pub fn from_html(html: &str) -> Result<HtmlImport, ImportError> {
    from_html_within(html, &Budget::usual())
}

pub(crate) fn from_html_within(html: &str, budget: &Budget) -> Result<HtmlImport, ImportError> {
    if html.len() > MAX_HTML_BYTES {
        return Err(ImportError::TooLarge);
    }
    let tree = Tree::read(without_clipboard_header(html), budget)?;
    let mut sheet = Sheet::default();
    for text in tree.style_sheets() {
        budget.check()?;
        sheet.add(&text);
    }
    Reader::new(&tree, &sheet, budget).read()
}

fn without_clipboard_header(html: &str) -> &str {
    if !html.starts_with(CLIPBOARD_HEADER) {
        return html;
    }
    let start = html.find('<').unwrap_or(html.len());
    html.get(start..).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::{MAX_HTML_BYTES, from_html, from_html_within};
    use crate::ImportError;
    use crate::budget::Budget;
    use std::time::{Duration, Instant};

    #[test]
    fn work_without_end_and_too_much_text_are_refused() {
        let spent = Budget::of(Duration::ZERO);
        let read = from_html_within("<p>a</p>", &spent);
        assert_eq!(read, Err(ImportError::TooComplex));
        let large = "a".repeat(MAX_HTML_BYTES + 1);
        assert_eq!(from_html(&large), Err(ImportError::TooLarge));
    }

    #[test]
    fn work_that_grows_with_the_square_of_the_input_is_stopped() {
        let rules = "p{color:red}".repeat(100_000);
        let styled = format!("<style>{rules}</style>{}", "<p>x".repeat(20_000));
        let named = (0..200_000).map(|index| format!("a{index}=1 "));
        let crowded = format!("<p {}>x", named.collect::<String>());
        for html in [styled, crowded] {
            let start = Instant::now();
            let read = from_html_within(&html, &Budget::of(Duration::from_millis(300)));
            assert_eq!(read, Err(ImportError::TooComplex));
            assert!(start.elapsed() < Duration::from_secs(10));
        }
    }
}
