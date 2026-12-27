use crate::edit::heading_title;
use crate::{Content, Document, Id, MAX_HEADING_LEVEL, Node, NodeKind, ResolvedStyles, attribute};
use std::sync::Arc;

const USUAL_LEVELS: u8 = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentsEntry {
    pub heading: Id,
    pub level: u8,
    pub title: String,
}

impl ContentsEntry {
    pub fn all_of(document: &Document, styles: &ResolvedStyles) -> Arc<[Self]> {
        let headings = document.body_blocks().filter_map(|node| {
            let level = styles.built_in_base(node.style).heading_level();
            let title = (level > 0).then(|| heading_title(node))?;
            (!title.is_empty()).then_some(Self {
                heading: node.id,
                level,
                title,
            })
        });
        headings.collect()
    }
}

impl Node {
    pub fn contents() -> Self {
        Self::new(NodeKind::Contents, Content::Leaf)
    }

    pub fn contents_levels(&self) -> u8 {
        let levels = self.attributes.get(attribute::CONTENTS_LEVELS);
        let levels = levels.and_then(serde_json::Value::as_u64);
        let levels = levels.and_then(|levels| u8::try_from(levels).ok());
        levels.map_or(USUAL_LEVELS, |levels| levels.clamp(1, MAX_HEADING_LEVEL))
    }
}
