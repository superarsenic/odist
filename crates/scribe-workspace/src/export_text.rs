use crate::Format;
use scribe_core::{Document, StyleSheet};
use scribe_interchange::{Assets, to_json, to_markdown, to_plain_text};

const PREVIEW_LENGTH: usize = 6000;

pub fn text_of(
    format: Format,
    document: &Document,
    sheet: &StyleSheet,
    assets: &Assets,
    image_folder: Option<&str>,
) -> Option<String> {
    match (format, image_folder) {
        (Format::Pdf, _) => None,
        (Format::Markdown, Some(folder)) => Some(to_markdown(document, sheet, assets, folder)),
        (Format::Markdown, None) => Some(to_markdown(document, sheet, &Assets::new(), "")),
        (Format::Text, _) => Some(to_plain_text(document)),
        (Format::Json, _) => Some(to_json(document, assets)),
    }
}

pub fn preview_of(mut text: String) -> String {
    if let Some((end, _)) = text.char_indices().nth(PREVIEW_LENGTH) {
        text.truncate(end);
        text.push('…');
    }
    text
}
