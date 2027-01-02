use crate::document_layout::DocumentLayout;
use crate::units::{layout_units, points};
use crate::written::{Indents, LARGEST_INDENT_SHARE, indents_of};
use odist_core::Position;
use odist_core::style::{MAX_INDENT, TabStops, USUAL_TAB_DISTANCE};

const NEAREST_TAB_STOP: f64 = 1.0;
const ROUNDING: f32 = 0.5;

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

    pub fn place_of_tab(&self, points: f64) -> Option<f32> {
        self.indents?;
        let distance = layout_units(points);
        (distance <= self.width + ROUNDING).then(|| self.x_at(distance))
    }

    pub fn tab_at(&self, x: f32) -> Option<f64> {
        self.indents?;
        let most = points(self.width.into()).floor().max(NEAREST_TAB_STOP);
        let wanted = points(self.distance_from_start(x).into()).round();
        Some(wanted.clamp(NEAREST_TAB_STOP, most))
    }

    pub fn usual_tabs(&self, stops: &TabStops) -> Vec<f32> {
        let last = stops.all().last().map_or(0.0, |stop| stop.at);
        let first = (last / USUAL_TAB_DISTANCE).floor() as u32 + 1;
        let places = (first..).map(|index| f64::from(index) * USUAL_TAB_DISTANCE);
        places.map_while(|at| self.place_of_tab(at)).collect()
    }

    pub fn has_start_on_the_right(&self) -> bool {
        self.is_right_to_left
    }

    pub fn text_edges(&self) -> [f32; 2] {
        [self.left, self.left + self.width]
    }
}

impl DocumentLayout {
    pub fn tab_stops(&self, caret: Position) -> TabStops {
        let node = self.document.node(caret.node);
        node.map_or_else(TabStops::default, |node| {
            let look = self.settings.styles.paragraph_of(node);
            look.tab_stops.clone()
        })
    }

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
