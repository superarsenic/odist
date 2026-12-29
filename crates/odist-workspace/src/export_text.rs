use crate::Format;
use odist_core::edit::with_given_tags_in_text;
use odist_core::{Document, StyleSheet};
use odist_interchange::{Assets, Listed, MarkdownChoices, markdown_with, plain_text_with, to_json};

const PREVIEW_LENGTH: usize = 6000;

pub fn as_exported(format: Format, document: Document, with_tags: bool) -> Document {
    if with_tags && format == Format::Markdown {
        with_given_tags_in_text(&document)
    } else {
        document
    }
}

pub fn text_of(
    format: Format,
    document: &Document,
    sheet: &StyleSheet,
    assets: &Assets,
    image_folder: Option<&str>,
    listed: &Listed,
    choices: MarkdownChoices,
) -> Option<String> {
    match (format, image_folder) {
        (Format::Pdf | Format::Word | Format::OpenDocument, _) => None,
        (Format::Markdown, Some(folder)) => Some(markdown_with(
            document, sheet, assets, folder, listed, choices,
        )),
        (Format::Markdown, None) => Some(markdown_with(
            document,
            sheet,
            &Assets::new(),
            "",
            listed,
            choices,
        )),
        (Format::Text, _) => Some(plain_text_with(document, listed)),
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
