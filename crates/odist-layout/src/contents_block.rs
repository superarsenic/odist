use crate::document_layout::DocumentLayout;
use odist_core::{ContentsEntry, Id, Node, NodeKind};
use odist_scene::{Point, Rectangle};
use std::ops::Range;
use std::sync::Arc;

const NO_ENTRIES: &str = "Table of contents";
const INDENT_PER_LEVEL: f32 = 1.5;

#[derive(Clone, Debug)]
pub(crate) struct WrittenEntry {
    pub(crate) heading: Id,
    pub(crate) lines: Range<usize>,
}

#[derive(Clone, Debug)]
pub(crate) struct WrittenContents {
    pub(crate) source: Arc<[ContentsEntry]>,
    pub(crate) entries: Vec<WrittenEntry>,
}

pub(crate) fn is_contents(node: &Node) -> bool {
    node.kind == NodeKind::Contents
}

pub(crate) fn label_without_entries(node: &Node, entries: &[ContentsEntry]) -> Option<String> {
    let is_empty = is_contents(node) && shown_entries(node, entries).next().is_none();
    is_empty.then(|| NO_ENTRIES.to_owned())
}

pub(crate) fn shown_entries<'a>(
    node: &Node,
    entries: &'a [ContentsEntry],
) -> impl Iterator<Item = &'a ContentsEntry> {
    let levels = node.contents_levels();
    entries.iter().filter(move |entry| entry.level <= levels)
}

pub(crate) fn indent_of(entry: &ContentsEntry, text_size: f32) -> f32 {
    f32::from(entry.level.saturating_sub(1)) * INDENT_PER_LEVEL * text_size
}

impl DocumentLayout {
    pub(crate) fn follow_headings(&mut self) {
        let entries = if self.blocks.has_contents() {
            ContentsEntry::all_of(&self.document, &self.settings.styles)
        } else {
            Arc::default()
        };
        if self.settings.entries != entries {
            self.settings.entries = entries;
            self.blocks.mark_contents_stale();
        }
    }

    pub fn contents_entry_at(&mut self, point: Point) -> Option<(Id, Rectangle)> {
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
                    return Some((entry.heading, words));
                }
            }
        }
        None
    }
}
