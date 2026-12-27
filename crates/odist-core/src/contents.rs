use crate::edit::heading_title;
use crate::{
    Content, Document, Id, MAX_HEADING_LEVEL, Node, NodeKind, ResolvedStyles, StyleRef, attribute,
};
use std::sync::Arc;

const USUAL_LEVELS: u8 = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentsEntry {
    pub document: Id,
    pub heading: Id,
    pub level: u8,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChapterHeadings {
    pub document: Id,
    pub name: Arc<str>,
    pub title: Option<ContentsEntry>,
    pub entries: Arc<[ContentsEntry]>,
}

impl ChapterHeadings {
    pub fn of(document: &Document, name: Arc<str>, styles: &ResolvedStyles) -> Self {
        let entries = ContentsEntry::all_of(document, styles);
        let is_list = entries.is_empty() && document.blocks().any(|node| node.lists_project());
        let title = (!is_list).then(|| title_of(document, &name, styles));
        Self {
            document: document.id(),
            title: title.flatten(),
            name,
            entries,
        }
    }
}

fn title_of(document: &Document, name: &str, styles: &ResolvedStyles) -> Option<ContentsEntry> {
    let mut titles = document.body_blocks().filter_map(|node| {
        let is_title = styles.built_in_base(node.style) == StyleRef::Title;
        let title = is_title.then(|| heading_title(node))?;
        (!title.is_empty()).then_some((node.id, title))
    });
    let (heading, title) = titles.next().or_else(|| {
        let first = document.first_block()?;
        (!name.is_empty()).then(|| (first.id, name.to_owned()))
    })?;
    Some(ContentsEntry {
        document: document.id(),
        heading,
        level: ContentsEntry::CHAPTER,
        title,
    })
}

impl ContentsEntry {
    pub const CHAPTER: u8 = 0;

    pub fn all_of(document: &Document, styles: &ResolvedStyles) -> Arc<[Self]> {
        let headings = document.body_blocks().filter_map(|node| {
            let level = styles.built_in_base(node.style).heading_level();
            let title = (level > 0).then(|| heading_title(node))?;
            (!title.is_empty()).then_some(Self {
                document: document.id(),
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

    pub fn contents_of_project() -> Self {
        let node = Self::contents();
        let of_project = Some(true.into());
        Self {
            attributes: node
                .attributes
                .with(attribute::CONTENTS_OF_PROJECT, of_project),
            ..node
        }
    }

    pub fn lists_project(&self) -> bool {
        let of_project = self.attributes.get(attribute::CONTENTS_OF_PROJECT);
        let is_on = of_project.and_then(serde_json::Value::as_bool);
        self.kind == NodeKind::Contents && is_on == Some(true)
    }

    pub fn lists_chapter_titles(&self) -> bool {
        let titles = self.attributes.get(attribute::CONTENTS_CHAPTER_TITLES);
        self.lists_project() && titles.and_then(serde_json::Value::as_bool) != Some(false)
    }

    pub fn contents_levels(&self) -> u8 {
        let levels = self.attributes.get(attribute::CONTENTS_LEVELS);
        let levels = levels.and_then(serde_json::Value::as_u64);
        let levels = levels.and_then(|levels| u8::try_from(levels).ok());
        levels.map_or(USUAL_LEVELS, |levels| levels.clamp(1, MAX_HEADING_LEVEL))
    }
}
