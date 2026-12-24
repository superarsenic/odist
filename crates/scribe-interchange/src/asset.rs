use scribe_core::{Document, NodeKind, Text};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

pub const IMAGE_OBJECT: &str = "scribe.core/image";
pub const MAX_ASSET_BYTES: usize = 64 * 1024 * 1024;

const ASSET: &str = "asset";
const IMAGE_TYPES: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];

pub type Assets = BTreeMap<String, Asset>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    pub media_type: String,
    pub bytes: Arc<[u8]>,
}

impl Asset {
    pub fn image(media_type: &str, bytes: &[u8]) -> Option<Self> {
        let is_readable = IMAGE_TYPES.contains(&media_type) && bytes.len() <= MAX_ASSET_BYTES;
        is_readable.then(|| Self {
            media_type: media_type.to_owned(),
            bytes: bytes.into(),
        })
    }

    pub fn id(&self) -> String {
        let digest = Sha256::digest(&self.bytes);
        digest.iter().map(|byte| format!("{byte:02x}")).collect()
    }
}

pub fn assets_used_by(document: &Document) -> BTreeSet<&str> {
    let mut used = BTreeSet::new();
    for node in document.blocks() {
        if node.kind == NodeKind::Image {
            used.extend(node.attributes.get(ASSET).and_then(Value::as_str));
        }
        let objects = node.text().map_or(&[][..], Text::runs).iter();
        used.extend(
            objects
                .filter_map(|run| run.marks.object.as_deref())
                .filter(|object| &*object.kind == IMAGE_OBJECT)
                .filter_map(|object| object.data.get(ASSET)?.as_str()),
        );
    }
    used
}
