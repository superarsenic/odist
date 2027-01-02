use crate::document_layout::DocumentLayout;
use crate::units::points;
use crate::written::{Indents, LARGEST_INDENT_SHARE, indents_of};
use odist_core::Position;
use odist_core::style::MAX_INDENT;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Indent {
    Start,
    End,
    FirstLine,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ruled {
    pub page_left: f32,
    pub column_left: f32,
    pub column_width: f32,
    left: f32,
    width: f32,
    indents: Option<Indents>,
    is_right_to_left: bool,
}

impl Ruled {
    fn x_at(&self, distance: f32) -> f32 {
        if self.is_right_to_left {
            self.left + self.width - distance
        } else {
            self.left + distance
        }
    }

    fn distance_from_start(&self, x: f32) -> f32 {
        if self.is_right_to_left {
            self.left + self.width - x
        } else {
            x - self.left
        }
    }

    pub fn place_of(&self, indent: Indent) -> Option<f32> {
        let indents = self.indents?;
        match indent {
            Indent::Start => Some(self.x_at(indents.start)),
            Indent::End => Some(self.x_at(self.width - indents.end)),
            Indent::FirstLine => indents
                .can_have_first_line
                .then(|| self.x_at(indents.start + indents.first_line)),
        }
    }

    pub fn points_at(&self, indent: Indent, x: f32) -> Option<f64> {
        let indents = self.indents?;
        let from_start = self.distance_from_start(x);
        let widest = self.width * LARGEST_INDENT_SHARE;
        let (wanted, least, most) = match indent {
            Indent::Start => (
                from_start - indents.of_levels,
                0.0,
                widest - indents.end - indents.of_levels,
            ),
            Indent::End => (self.width - from_start, 0.0, widest - indents.start),
            Indent::FirstLine => (
                from_start - indents.start,
                -indents.start,
                (self.width - indents.start - indents.end) * LARGEST_INDENT_SHARE,
            ),
        };
        let within = points(wanted.clamp(least, most.max(least)).into());
        Some(within.round().clamp(-MAX_INDENT, MAX_INDENT))
    }
}

impl DocumentLayout {
    pub fn ruled(&mut self, caret: Position) -> Option<Ruled> {
        let written = self.paragraph(caret.node)?;
        let is_right_to_left = written.layout().is_right_to_left();
        let line = self.line_of_caret(caret)?;
        let place = self.line_place(caret.node, line)?;
        let area = self.blocks.area_of(caret.node)?;
        let node = self.document.node(caret.node)?;
        let paper = self.sheet.paper();
        let page_left = paper.zip(place.page);
        Some(Ruled {
            page_left: page_left.map_or(0.0, |(paper, page)| paper.page_left(page)),
            column_left: place.x,
            column_width: self.settings.columns.width(area.columns),
            left: place.x + area.left,
            width: area.room.width,
            indents: indents_of(&self.settings.styles, node, &area.room),
            is_right_to_left,
        })
    }
}
