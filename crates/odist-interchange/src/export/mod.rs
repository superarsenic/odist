mod content;
mod contents;
mod goal;
mod html;
mod inline;
mod lists;
mod markdown;
mod plain;

pub use content::ContentOf;
pub use contents::{Listed, headings_to_link};
pub use goal::{Goal, GoalHeading};
pub use html::table::{HAIRLINE_COLOR, HAIRLINE_WIDTH};
pub use html::{to_html, to_html_fragment};
pub use markdown::{DEFAULT_IMAGE_FOLDER, MarkdownChoices, markdown_with, to_markdown};
pub use plain::{plain_text_with, to_plain_text};

use odist_core::{Document, Id, Node, Numbers};

fn list_label(numbers: &Numbers, node: &Node) -> String {
    let label = node
        .list()
        .map(|item| item.label(numbers.list_number(node.id)));
    match label.filter(|label| !label.is_empty()) {
        Some(label) => label + " ",
        None => String::new(),
    }
}

fn joined_blocks(
    document: &Document,
    numbers: &Numbers,
    cell: Id,
    separator: &str,
    render: impl Fn(&Node) -> String,
) -> String {
    let mut parts = Vec::new();
    for node in document.blocks_within(cell) {
        let content = render(node);
        if !content.is_empty() {
            parts.push(list_label(numbers, node) + &content);
        }
    }
    parts.join(separator)
}
