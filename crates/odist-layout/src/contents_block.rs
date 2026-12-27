use crate::document_layout::DocumentLayout;
use odist_core::{ChapterHeadings, ContentsEntry, Id, MAX_HEADING_LEVEL, Node, NodeKind};
use odist_scene::{Point, Rectangle};
use std::ops::Range;
use std::sync::Arc;

const NO_ENTRIES: &str = "Table of contents";

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Headings {
    chapter: Arc<[ContentsEntry]>,
    project: Arc<[ContentsEntry]>,
}

#[derive(Clone, Debug)]
pub(crate) struct WrittenEntry {
    pub(crate) document: Id,
    pub(crate) heading: Id,
    pub(crate) lines: Range<usize>,
}

#[derive(Clone, Debug)]
pub(crate) struct WrittenContents {
    pub(crate) source: Arc<Headings>,
    pub(crate) entries: Vec<WrittenEntry>,
}

pub(crate) fn is_contents(node: &Node) -> bool {
    node.kind == NodeKind::Contents
}

pub(crate) fn label_without_entries(node: &Node, entries: &Headings) -> Option<String> {
    let is_empty = is_contents(node) && shown_entries(node, entries).next().is_none();
    is_empty.then(|| NO_ENTRIES.to_owned())
}

pub(crate) fn shown_entries<'a>(
    node: &Node,
    headings: &'a Headings,
) -> impl Iterator<Item = ContentsEntry> + 'a {
    let levels = node.contents_levels();
    let entries = if node.lists_project() {
        &headings.project
    } else {
        &headings.chapter
    };
    let first = u8::from(!node.lists_chapter_titles());
    let shown = entries
        .iter()
        .filter(move |entry| (first..=levels).contains(&entry.level));
    shown.map(move |entry| ContentsEntry {
        level: (entry.level + 1 - first).min(MAX_HEADING_LEVEL),
        ..entry.clone()
    })
}

impl DocumentLayout {
    pub(crate) fn follow_headings(&mut self) {
        let entries = if self.blocks.has_contents() {
            let chapter = ContentsEntry::all_of(&self.document, &self.settings.styles);
            let project = self.headings_of_project(&chapter);
            Headings { chapter, project }
        } else {
            Headings::default()
        };
        if *self.settings.entries != entries {
            self.settings.entries = Arc::new(entries);
            self.blocks.mark_contents_stale();
        }
    }

    fn headings_of_project(&self, own: &Arc<[ContentsEntry]>) -> Arc<[ContentsEntry]> {
        if !self.blocks.lists_project() {
            return Arc::default();
        }
        if self.project_headings.is_empty() {
            return Arc::clone(own);
        }
        let chapters = self.project_headings.iter();
        let mut entries = Vec::new();
        for chapter in chapters {
            let current = (chapter.document == self.document.id()).then(|| {
                let name = Arc::clone(&chapter.name);
                ChapterHeadings::of(&self.document, name, &self.settings.styles)
            });
            let chapter = current.as_ref().unwrap_or(chapter);
            entries.extend(chapter.title.clone());
            entries.extend(chapter.entries.iter().cloned());
        }
        entries.into()
    }

    pub fn lists_project(&self) -> bool {
        self.blocks.lists_project()
    }

    pub fn show_project_headings(&mut self, headings: Arc<[ChapterHeadings]>) -> bool {
        if self.project_headings == headings {
            return false;
        }
        self.project_headings = headings;
        let before = Arc::clone(&self.settings.entries);
        self.follow_headings();
        let is_changed = !Arc::ptr_eq(&before, &self.settings.entries);
        if is_changed {
            self.show();
        }
        is_changed
    }

    pub fn listed_headings(&self, contents: Id) -> Vec<ContentsEntry> {
        let node = self
            .document
            .node(contents)
            .filter(|node| is_contents(node));
        let shown = node.map(|node| shown_entries(node, &self.settings.entries));
        shown.into_iter().flatten().collect()
    }

    pub fn contents_entry_at(&mut self, point: Point) -> Option<((Id, Id), Rectangle)> {
        let node = self.hit_test(point)?.node;
        let written = self.paragraph(node)?;
        for entry in &written.contents()?.entries {
            for line in entry.lines.clone() {
                let Some(area) = self.line_area(node, line).map(|line| line.area) else {
                    continue;
                };
                let shown = written.layout().lines().get(line)?;
                let (first, last) = shown.runs.first().zip(shown.runs.last())?;
                let words = Rectangle::new(
                    area.x + first.x,
                    area.y,
                    last.right() - first.x,
                    area.height,
                );
                if words.contains(point) {
                    return Some(((entry.document, entry.heading), words));
                }
            }
        }
        None
    }
}
