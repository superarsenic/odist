use crate::document_layout::DocumentLayout;
use crate::markers::Marker;
use odist_core::{ChapterHeadings, ContentsEntry, Headings, Id, Node, NodeKind, PagesOfHeadings};
use odist_scene::{Point, Rectangle};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

const NO_ENTRIES: &str = "Table of contents";

#[derive(Debug)]
pub(crate) struct WrittenEntry {
    pub(crate) document: Id,
    pub(crate) heading: Id,
    pub(crate) lines: Range<usize>,
    pub(crate) page_number: Vec<Marker>,
}

#[derive(Debug)]
pub(crate) struct WrittenContents {
    pub(crate) source: Arc<Headings>,
    pub(crate) entries: Vec<WrittenEntry>,
}

pub(crate) fn is_contents(node: &Node) -> bool {
    node.kind == NodeKind::Contents
}

pub(crate) fn label_without_entries(node: &Node, entries: &Headings) -> Option<String> {
    let is_empty = is_contents(node) && entries.shown(node).next().is_none();
    is_empty.then(|| NO_ENTRIES.to_owned())
}

impl DocumentLayout {
    pub(crate) fn follow_headings(&mut self) {
        let entries = if self.blocks.has_contents() {
            let project = if self.blocks.lists_project() {
                &self.project_headings[..]
            } else {
                &[]
            };
            let mut headings = Headings::of(&self.document, &self.settings.styles, project);
            headings.pages = self.heading_pages.clone();
            headings
        } else {
            Headings::default()
        };
        if *self.settings.entries != entries {
            self.settings.entries = Arc::new(entries);
            self.blocks.mark_contents_stale();
        }
    }

    pub fn headings(&self) -> &Arc<Headings> {
        &self.settings.entries
    }

    pub fn lists_project(&self) -> bool {
        self.blocks.lists_project()
    }

    pub fn numbers_project(&self) -> bool {
        self.blocks.numbers_project()
    }

    pub fn show_project_numbers(&mut self, numbers: Arc<HashMap<(Id, Id), String>>) -> bool {
        let is_changed = self.project_numbers != numbers;
        self.project_numbers = numbers;
        is_changed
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

    pub fn show_pages_of_headings(&mut self, pages: Option<Arc<PagesOfHeadings>>) -> bool {
        if self.heading_pages == pages {
            return false;
        }
        self.heading_pages = pages;
        let before = Arc::clone(&self.settings.entries);
        self.follow_headings();
        let is_changed = !Arc::ptr_eq(&before, &self.settings.entries);
        if is_changed {
            self.show();
        }
        is_changed
    }

    pub fn number_headings(&mut self) -> bool {
        let paper = self.sheet.paper().copied();
        let Some(paper) = paper.filter(|_| self.blocks.has_contents()) else {
            return self.show_pages_of_headings(None);
        };
        if !self.is_finished() && self.heading_pages.is_some() {
            return false;
        }
        let setup = paper.setup();
        let mut pages = PagesOfHeadings {
            widest: setup.wide_page_number().into(),
            ..PagesOfHeadings::default()
        };
        if self.is_finished() {
            let own = self.settings.entries.of_chapter().iter();
            let numbers = own.filter_map(|entry| {
                let page = self.line_place(entry.heading, 0)?.page?;
                let number = setup.number_of_page(paper.pages_before + page);
                Some(((entry.document, entry.heading), number))
            });
            pages.in_chapter = Arc::new(numbers.collect());
        }
        pages.in_project = Arc::clone(if self.project_headings.is_empty() {
            &pages.in_chapter
        } else {
            &self.project_numbers
        });
        self.show_pages_of_headings(Some(Arc::new(pages)))
    }

    pub fn listed_lines_on(&mut self, page: u32) -> Vec<((Id, Id), Rectangle)> {
        let blocks = self.document.blocks().filter(|node| is_contents(node));
        let blocks: Vec<Id> = blocks.map(|node| node.id).collect();
        let mut found = Vec::new();
        for block in blocks {
            let Some(written) = self.paragraph(block) else {
                continue;
            };
            for entry in written.contents().iter().flat_map(|listed| &listed.entries) {
                for line in entry.lines.clone() {
                    let area = self.line_area(block, line);
                    let area = area.filter(|line| line.page == Some(page));
                    found.extend(area.map(|line| ((entry.document, entry.heading), line.area)));
                }
            }
        }
        found
    }

    pub fn listed_headings(&self, contents: Id) -> Vec<ContentsEntry> {
        let node = self
            .document
            .node(contents)
            .filter(|node| is_contents(node));
        let shown = node.map(|node| self.settings.entries.shown(node));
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
