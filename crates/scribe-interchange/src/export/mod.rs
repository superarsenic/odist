mod content;
mod html;
mod inline;
mod lists;
mod markdown;
mod plain;

pub use html::{to_html, to_html_fragment};
pub use markdown::{DEFAULT_IMAGE_FOLDER, to_markdown};
pub use plain::to_plain_text;

use scribe_core::{Document, Id, Node, Numbers};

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
