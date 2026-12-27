use crate::edit::heading_title;
use crate::{
    Content, Document, Id, MAX_HEADING_LEVEL, Node, NodeKind, ResolvedStyles, StyleRef, attribute,
};
use std::collections::HashMap;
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

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Headings {
    chapter: Arc<[ContentsEntry]>,
    project: Arc<[ContentsEntry]>,
    pub pages: Option<Arc<PagesOfHeadings>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PagesOfHeadings {
    pub in_chapter: Arc<HashMap<(Id, Id), String>>,
    pub in_project: Arc<HashMap<(Id, Id), String>>,
    pub widest: Arc<str>,
}

impl PagesOfHeadings {
    pub fn number_in(&self, contents: &Node, heading: (Id, Id)) -> Option<&str> {
        let numbers = if contents.lists_project() {
            &self.in_project
        } else {
            &self.in_chapter
        };
        numbers.get(&heading).map(String::as_str)
    }
}

impl Headings {
    pub fn of_chapter(&self) -> &[ContentsEntry] {
        &self.chapter
    }

    pub fn of(document: &Document, styles: &ResolvedStyles, project: &[ChapterHeadings]) -> Self {
        let chapter = ContentsEntry::all_of(document, styles);
        if project.is_empty() {
            return Self {
                project: Arc::clone(&chapter),
                chapter,
                pages: None,
            };
        }
        let mut entries = Vec::new();
        for listed in project {
            let current = (listed.document == document.id())
                .then(|| ChapterHeadings::of(document, Arc::clone(&listed.name), styles));
            let listed = current.as_ref().unwrap_or(listed);
            entries.extend(listed.title.clone());
            entries.extend(listed.entries.iter().cloned());
        }
        Self {
            chapter,
            project: entries.into(),
            pages: None,
        }
    }

    pub fn shown(&self, contents: &Node) -> impl Iterator<Item = ContentsEntry> + '_ {
        let levels = contents.contents_levels();
        let entries = if contents.lists_project() {
            &self.project
        } else {
            &self.chapter
        };
        let first = u8::from(!contents.lists_chapter_titles());
        let shown = entries
            .iter()
            .filter(move |entry| (first..=levels).contains(&entry.level));
        shown.map(move |entry| ContentsEntry {
            level: (entry.level + 1 - first).min(MAX_HEADING_LEVEL),
            ..entry.clone()
        })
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

    pub fn shows_page_numbers(&self) -> bool {
        let numbers = self.attributes.get(attribute::CONTENTS_PAGE_NUMBERS);
        self.kind == NodeKind::Contents
            && numbers.and_then(serde_json::Value::as_bool) != Some(false)
    }

    pub fn contents_levels(&self) -> u8 {
        let levels = self.attributes.get(attribute::CONTENTS_LEVELS);
        let levels = levels.and_then(serde_json::Value::as_u64);
        let levels = levels.and_then(|levels| u8::try_from(levels).ok());
        levels.map_or(USUAL_LEVELS, |levels| levels.clamp(1, MAX_HEADING_LEVEL))
    }
}
