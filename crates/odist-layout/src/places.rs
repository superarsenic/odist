use crate::boxes::PlacedArea;
use crate::descent::Seen;
use crate::document_layout::DocumentLayout;
use crate::paged::PageThings;
use crate::tables::{PlacedRows, RowsPlace};
use crate::written::{WrittenObject, WrittenParagraph};
use odist_core::{CharOffset, Id, Position};
use odist_scene::{Point, Rectangle};
use std::ops::{Range, RangeInclusive};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineArea {
    pub area: Rectangle,
    pub page: Option<u32>,
    pub column: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LinePlace {
    pub(crate) x: f32,
    pub(crate) text_top: f64,
    pub(crate) page: Option<u32>,
    pub(crate) column: u8,
}

pub(crate) struct Piece {
    pub(crate) id: Id,
    pub(crate) index: usize,
    pub(crate) lines: Range<usize>,
    pub(crate) column: InColumn,
    pub(crate) text_top: f64,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct InColumn {
    pub(crate) x: f32,
    pub(crate) page: u32,
    pub(crate) index: u8,
    pub(crate) columns: u8,
}

impl InColumn {
    pub(crate) fn is_last_of_several(&self) -> bool {
        self.index > 0 && self.index + 1 == self.columns
    }
}

pub(crate) struct PlacedBox {
    pub(crate) id: Id,
    pub(crate) areas: Vec<PlacedArea>,
}

#[derive(Default)]
pub(crate) struct Things<'a> {
    pub(crate) pieces: Vec<Piece>,
    pub(crate) boxes: Vec<PlacedBox>,
    pub(crate) tables: Vec<PlacedRows<'a>>,
}

pub(crate) struct Shown {
    pub(crate) node: Id,
    pub(crate) written: Arc<WrittenParagraph>,
    pub(crate) left: f32,
    pub(crate) text_top: f64,
    pub(crate) lines: Range<usize>,
}

impl Shown {
    pub(crate) fn rectangles(&self, range: Range<CharOffset>, continues: bool) -> Vec<Rectangle> {
        let shown = self.written.shown_offset(range.start)..self.written.shown_offset(range.end);
        self.lines
            .clone()
            .flat_map(|line| {
                self.written
                    .layout()
                    .selection_on_line(line, shown.clone(), continues)
            })
            .map(|area| self.place(area))
            .collect()
    }

    pub(crate) fn place(&self, area: Rectangle) -> Rectangle {
        let inside = self.written.place(area);
        Rectangle {
            x: inside.x + self.left,
            ..inside
        }
    }

    pub(crate) fn objects(&self) -> impl Iterator<Item = &WrittenObject> {
        let objects = self.written.objects().iter();
        objects.filter(|object| self.lines.contains(&object.line))
    }

    fn clipped(mut self, top: f64, bottom: f64) -> Self {
        if let Some(turned) = self.written.turned() {
            let end = self.text_top + f64::from(turned.length());
            if end <= top || self.text_top >= bottom {
                self.lines = 0..0;
            }
            return self;
        }
        let lines = self.written.layout().lines();
        let at = |y: f32| self.text_top + f64::from(y);
        let start = lines.partition_point(|line| at(line.bottom()) <= top);
        let end = lines.partition_point(|line| at(line.top) < bottom);
        let start = start.max(self.lines.start);
        self.lines = start..end.min(self.lines.end).max(start);
        self
    }
}

impl DocumentLayout {
    pub fn line_area(&mut self, node: Id, line: usize) -> Option<LineArea> {
        let written = self.paragraph(node)?;
        let place = self.line_place(node, line)?;
        let shown = written.layout().lines().get(line)?;
        let width = written.layout().max_width().unwrap_or(shown.width);
        let inside = written.place(Rectangle::new(0.0, shown.top, width, shown.height));
        let top = place.text_top + f64::from(inside.y) - self.top;
        Some(LineArea {
            area: Rectangle {
                x: place.x + self.blocks.left_of(node) + inside.x,
                y: top as f32,
                ..inside
            },
            page: place.page,
            column: place.column,
        })
    }

    pub fn character_at(&mut self, point: Point) -> Option<(Position, Rectangle)> {
        let hit = self.hit_test(point)?;
        let written = self.paragraph(hit.node)?;
        let layout = written.layout();
        let after = written.shown_offset(hit.offset);
        [layout.previous_grapheme(after), after]
            .into_iter()
            .find_map(|start| {
                let end = layout.next_grapheme(start);
                let line = layout.line_at(start);
                let areas = layout
                    .selection_on_line(line, start..end, false)
                    .into_iter();
                let mut placed =
                    areas.filter_map(|area| self.area_on_line(&written, hit.node, line, area));
                let area = placed.find(|area| area.contains(point))?;
                let position = Position {
                    node: hit.node,
                    offset: written.document_offset(start),
                };
                Some((position, area))
            })
    }

    pub fn page_of(&mut self, position: Position) -> Option<u32> {
        self.paragraph(position.node)?;
        let line = self.line_of_caret(position)?;
        self.line_place(position.node, line)?.page
    }

    pub fn page_area(&self, page: u32) -> Option<Rectangle> {
        let paper = self.sheet.paper()?;
        if page >= self.page_count()?.pages {
            return None;
        }
        let top = paper.page_top(page) - self.top;
        Some(Rectangle::new(
            paper.page_left(page) - paper.margin_left,
            top as f32,
            paper.width,
            paper.height,
        ))
    }

    pub(crate) fn text_left(&self, node: Id) -> f32 {
        let inside = self
            .blocks
            .written(node)
            .map_or(0.0, |written| written.left());
        self.blocks.left_of(node) + inside
    }

    pub(crate) fn line_of_caret(&self, position: Position) -> Option<usize> {
        let layout = self.blocks.written(position.node)?.layout();
        let offset = self.caret_offset(position)?;
        Some(layout.line_at(offset))
    }

    pub(crate) fn line_place(&self, node: Id, line: usize) -> Option<LinePlace> {
        if self.sheet.paper().is_some() {
            return self.line_on_page(node, line);
        }
        let above = self.blocks.above_text(node);
        Some(LinePlace {
            x: 0.0,
            text_top: self.sheet.top_margin() + self.blocks.top_of(node)? + f64::from(above),
            page: None,
            column: 0,
        })
    }

    pub(crate) fn visible_pages(&self) -> RangeInclusive<u32> {
        let (Some(paper), Some(flow)) = (self.sheet.paper(), self.blocks.flow()) else {
            return RangeInclusive::new(1, 0);
        };
        let count = flow.page_count();
        let first = *paper.pages_at(self.top, count).start();
        let last = *paper.pages_at(self.top + self.view_height, count).end();
        first..=last
    }

    pub(crate) fn things_in_view(&self) -> PageThings<'_> {
        if self.sheet.paper().is_some() {
            return self.things_on_pages(self.visible_pages());
        }
        let margin = self.sheet.top_margin();
        let top = self.top - margin;
        let mut seen = self.blocks.seen_between(top, top + self.view_height);
        for leaf in &mut seen.leaves {
            leaf.top += margin;
        }
        for (_, top) in &mut seen.boxes {
            *top += margin;
        }
        for table in &mut seen.tables {
            table.rows_top += margin;
        }
        let mut own = Things::default();
        self.add_seen(seen, InColumn::default(), &mut own);
        PageThings {
            own,
            repeated: Things::default(),
        }
    }

    pub(crate) fn add_seen(&self, seen: Seen, column: InColumn, things: &mut Things<'_>) {
        things.pieces.extend(seen.leaves.iter().map(|leaf| Piece {
            id: leaf.id,
            index: leaf.index,
            lines: 0..self.blocks.line_count(leaf.id),
            column,
            text_top: leaf.top + f64::from(self.blocks.above_text(leaf.id)),
        }));
        let x = column.x;
        for (id, top) in seen.boxes {
            let area = self.box_area_at(id, top, x);
            things.boxes.extend(area.map(|area| PlacedBox {
                id,
                areas: vec![area],
            }));
        }
        things
            .tables
            .extend(seen.tables.into_iter().map(|table| PlacedRows {
                table: table.id,
                cells: table.cells,
                rows: table.rows,
                place: RowsPlace::Whole {
                    rows_top: table.rows_top,
                    x,
                },
            }));
    }

    pub(crate) fn shown(&self, pieces: &[Piece]) -> Vec<Shown> {
        let (top, bottom) = (self.top, self.top + self.view_height);
        pieces
            .iter()
            .filter_map(|piece| {
                Some(Shown {
                    node: piece.id,
                    written: self.blocks.written(piece.id)?.clone(),
                    left: piece.column.x + self.blocks.left_of(piece.id),
                    text_top: piece.text_top,
                    lines: piece.lines.clone(),
                })
            })
            .map(|shown| shown.clipped(top, bottom))
            .filter(|shown| !shown.lines.is_empty())
            .collect()
    }

    pub(crate) fn hit_on_page(&mut self, point: Point) -> Option<Position> {
        loop {
            let y = self.top + f64::from(point.y);
            let page = self
                .sheet
                .paper()?
                .page_at(point.x, y, self.blocks.flow()?.page_count());
            if !self.lay_out_pages(page..=page) {
                return self.hit_on_ready_page(page, point.x, y);
            }
            self.show();
        }
    }
}
