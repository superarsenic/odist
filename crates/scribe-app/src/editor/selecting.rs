use super::page::Page;
use scribe_core::{Document, Position, Selection};
use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Character,
    Word,
    Paragraph,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MouseSelection {
    unit: Unit,
    first: Selection,
}

impl Unit {
    pub fn of_clicks(count: usize) -> Self {
        match count {
            0 | 1 => Self::Character,
            2 => Self::Word,
            _ => Self::Paragraph,
        }
    }

    fn around(self, page: &mut Page, hit: Position) -> Selection {
        match self {
            Self::Character => Selection::at(hit),
            Self::Word => word_around(page, hit),
            Self::Paragraph => paragraph_around(page.document(), hit),
        }
    }
}

impl MouseSelection {
    pub fn start(page: &mut Page, hit: Position, unit: Unit) -> Self {
        Self {
            unit,
            first: unit.around(page, hit),
        }
    }

    pub fn extending(page: &Page, unit: Unit) -> Self {
        Self {
            unit,
            first: Selection::at(page.selection().anchor),
        }
    }

    pub fn reaching(self, page: &mut Page, hit: Position) -> Selection {
        let reached = self.unit.around(page, hit);
        let order = page
            .document()
            .compare_positions(reached.anchor, self.first.anchor);
        if order == Some(Ordering::Less) {
            Selection {
                anchor: self.first.caret,
                caret: reached.anchor,
            }
        } else {
            Selection {
                anchor: self.first.anchor,
                caret: reached.caret,
            }
        }
    }
}

fn word_around(page: &mut Page, hit: Position) -> Selection {
    let Some(paragraph) = page.layout_mut().paragraph(hit.node) else {
        return Selection::at(hit);
    };
    let layout = paragraph.layout();
    let start = layout.previous_word(layout.next_grapheme(hit.offset));
    let end = layout.next_word(start);
    Selection {
        anchor: Position::new(hit.node, start.0),
        caret: Position::new(hit.node, end.0),
    }
}

fn paragraph_around(document: &Document, hit: Position) -> Selection {
    let length = document.node(hit.node).map_or(0, |node| node.text_length());
    Selection {
        anchor: Position::new(hit.node, 0),
        caret: Position::new(hit.node, length),
    }
}

pub fn paragraph_edge(document: &Document, from: Position, down: bool) -> Position {
    let is_beside = |other: &scribe_core::Id| {
        document.footnote_holding(*other) == document.footnote_holding(from.node)
    };
    if down {
        let next = document.next_block(from.node).map(|node| node.id);
        return match next.filter(is_beside) {
            Some(next) => Position::new(next, 0),
            None => paragraph_around(document, from).caret,
        };
    }
    if from.offset.0 > 0 {
        return Position::new(from.node, 0);
    }
    let previous = document.previous_block(from.node).map(|node| node.id);
    Position::new(previous.filter(is_beside).unwrap_or(from.node), 0)
}
