use scribe_core::{Document, Node, NodeKind, Operation, Text, Transaction};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

pub const IMAGE_OBJECT: &str = "scribe.core/image";
pub const MAX_ASSET_BYTES: usize = 64 * 1024 * 1024;

const ASSET: &str = "asset";
const SHORT_ID_LENGTH: usize = 12;
const UNKNOWN_EXTENSION: &str = "bin";
const IMAGE_TYPES: [(&str, &str); 4] = [
    ("image/png", "png"),
    ("image/jpeg", "jpg"),
    ("image/gif", "gif"),
    ("image/webp", "webp"),
];

pub type Assets = BTreeMap<String, Asset>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    pub media_type: String,
    pub bytes: Arc<[u8]>,
}

impl Asset {
    pub fn image(media_type: &str, bytes: &[u8]) -> Option<Self> {
        let is_image = IMAGE_TYPES.iter().any(|(known, _)| *known == media_type);
        let is_readable = is_image && bytes.len() <= MAX_ASSET_BYTES;
        is_readable.then(|| Self {
            media_type: media_type.to_owned(),
            bytes: bytes.into(),
        })
    }

    pub fn id(&self) -> String {
        let digest = Sha256::digest(&self.bytes);
        digest.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    pub fn file_name(&self, id: &str) -> String {
        let mut known = IMAGE_TYPES.iter();
        let found = known.find(|(media_type, _)| *media_type == self.media_type);
        let extension = found.map_or(UNKNOWN_EXTENSION, |(_, extension)| extension);
        let short: String = id.chars().take(SHORT_ID_LENGTH).collect();
        format!("{short}.{extension}")
    }
}

pub fn assets_used_by(document: &Document) -> BTreeSet<&str> {
    let blocks = document.blocks();
    blocks.flat_map(|node| assets_of_block(node)).collect()
}

pub fn assets_placed_by(transaction: &Transaction) -> BTreeSet<&str> {
    let mut placed = BTreeSet::new();
    for operation in &transaction.operations {
        match operation {
            Operation::InsertNode { node, .. } => placed.extend(assets_of_block(node)),
            Operation::InsertText { text, .. } => placed.extend(assets_in_text(text)),
            _ => {}
        }
    }
    placed
}

fn assets_of_block(node: &Node) -> impl Iterator<Item = &str> {
    let own = node.attributes.get(ASSET).and_then(Value::as_str);
    let own = own.filter(|_| node.kind == NodeKind::Image);
    own.into_iter()
        .chain(node.text().into_iter().flat_map(assets_in_text))
}

fn assets_in_text(text: &Text) -> impl Iterator<Item = &str> {
    let objects = text
        .runs()
        .iter()
        .filter_map(|run| run.marks.object.as_deref());
    objects
        .filter(|object| &*object.kind == IMAGE_OBJECT)
        .filter_map(|object| object.data.get(ASSET)?.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Picture;
    use scribe_core::{DocumentParts, Id, InlineObject, Marks, Position, Selection, edit};
    use serde_json::json;

    fn document(nodes: Vec<Node>) -> Document {
        Document::from_parts(DocumentParts::in_order(Id::generate(), nodes)).unwrap()
    }

    fn picture_in_a_line() -> Node {
        let object = InlineObject {
            kind: IMAGE_OBJECT.into(),
            data: json!({ ASSET: "in a line" }),
        };
        let marks = Marks {
            object: Some(Arc::new(object)),
            ..Marks::default()
        };
        Node::paragraph(Text::marked("\u{fffc}", marks))
    }

    #[test]
    fn a_transaction_places_the_pictures_that_it_inserts() {
        let block = Picture {
            asset: "a block".into(),
            pixel_width: 1,
            pixel_height: 1,
            description: String::new(),
        };
        let copied = document(vec![picture_in_a_line(), block.to_block()]);
        let target = document(vec![Node::paragraph(Text::plain("text"))]);
        let start = Position::new(target.block_at(0).unwrap().id, 2);
        let edit = edit::paste_fragment(&target, Selection::at(start), &copied);
        assert_eq!(
            assets_placed_by(&edit),
            BTreeSet::from(["a block", "in a line"])
        );
        let typed = edit::insert_text(&target, Selection::at(start), "x");
        assert!(assets_placed_by(&typed).is_empty());
    }
}
