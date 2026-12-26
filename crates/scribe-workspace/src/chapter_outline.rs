use crate::{ProjectPath, ProjectPlace};
use scribe_core::edit::heading_title;
use scribe_core::{Document, Id, ResolvedStyles};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedHeading {
    pub paragraph: Id,
    pub level: u8,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChapterOutline {
    pub chapter: ProjectPath,
    pub document: Id,
    pub headings: Vec<ListedHeading>,
}

impl ChapterOutline {
    pub fn of(chapter: ProjectPath, document: &Document, styles: &ResolvedStyles) -> Self {
        let blocks = document
            .body_blocks()
            .filter(|node| styles.is_heading(node.style));
        let headings = blocks.map(|node| ListedHeading {
            paragraph: node.id,
            level: styles.built_in_base(node.style).heading_level(),
            title: heading_title(node),
        });
        Self {
            chapter,
            document: document.id(),
            headings: headings
                .filter(|heading| !heading.title.is_empty())
                .collect(),
        }
    }

    pub fn place(&self, heading: Option<&ListedHeading>) -> ProjectPlace {
        ProjectPlace {
            document: self.document,
            paragraph: heading.map(|heading| heading.paragraph),
        }
    }

    pub fn name_of(&self, paragraph: Option<Id>) -> String {
        let mut headings = self.headings.iter();
        let heading = headings.find(|heading| Some(heading.paragraph) == paragraph);
        match heading {
            Some(heading) => format!("{} › {}", self.chapter.title(), heading.title),
            None => self.chapter.title().to_owned(),
        }
    }
}
