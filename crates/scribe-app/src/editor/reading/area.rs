use crate::editor::Page;
use scribe_core::{Document, Id, Position};
use scribe_scene::Point;
use std::ops::Range;

pub const PARAGRAPHS_IN_AREA: usize = 300;
pub const LONGEST_AREA: usize = 2 * PARAGRAPHS_IN_AREA;
const LEAST_AHEAD: usize = 100;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    first: Option<Id>,
    last: Option<Id>,
}

impl Area {
    pub fn around(document: &Document, centre: usize) -> Self {
        let count = document.block_count();
        let latest_start = count.saturating_sub(PARAGRAPHS_IN_AREA);
        let start = centre
            .saturating_sub(PARAGRAPHS_IN_AREA / 2)
            .min(latest_start);
        let end = start + PARAGRAPHS_IN_AREA;
        let id_at = |index: usize| document.block_at(index).map(|block| block.id);
        Self {
            first: (start > 0).then(|| id_at(start)).flatten(),
            last: (end < count).then(|| id_at(end - 1)).flatten(),
        }
    }

    pub fn range(&self, document: &Document) -> Option<Range<usize>> {
        let start = match self.first {
            Some(id) => document.block_index(id)?,
            None => 0,
        };
        let end = match self.last {
            Some(id) => document.block_index(id)? + 1,
            None => document.block_count(),
        };
        (start < end).then_some(start..end)
    }

    pub fn serves(&self, document: &Document, centre: usize) -> bool {
        self.range(document).is_some_and(|range| {
            let starts_early = self.first.is_none() || centre >= range.start + LEAST_AHEAD;
            let ends_late = self.last.is_none() || centre + LEAST_AHEAD < range.end;
            range.contains(&centre) && starts_early && ends_late
        })
    }

    pub fn is_long(&self, document: &Document) -> bool {
        self.range(document)
            .is_some_and(|range| range.len() > LONGEST_AREA)
    }

    pub fn grown(self, document: &Document, centre: usize) -> Option<Self> {
        let range = self.range(document)?;
        if !range.contains(&centre) || centre < range.start + LEAST_AHEAD {
            return None;
        }
        let end = centre + PARAGRAPHS_IN_AREA - LEAST_AHEAD;
        let last = document.block_at(end).map(|block| block.id);
        Some(Self { last, ..self })
    }
}

pub fn centre_of(page: &mut Page) -> usize {
    let caret = page.selection().caret.node;
    let bottom = page.layout().view_height() as f32;
    let mut block_at = |y: f32| {
        let Position { node, .. } = page.layout_mut().hit_test(Point { x: 0.0, y })?;
        page.document().block_index(node)
    };
    let shown = block_at(0.0).zip(block_at(bottom));
    let caret = page.document().block_index(caret).unwrap_or_default();
    match shown {
        Some((first, last)) if !(first..=last).contains(&caret) => first,
        _ => caret,
    }
}
