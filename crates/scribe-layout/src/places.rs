use crate::document_layout::DocumentLayout;
use crate::flow::Leaf;
use crate::written::WrittenParagraph;
use scribe_core::{CharOffset, Id, Position};
use scribe_scene::{Point, Rectangle};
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
    page: Option<u32>,
    column: u8,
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
            .map(|area| Rectangle {
                x: area.x + self.left,
                ..area
            })
            .collect()
    }

    fn clipped(mut self, top: f64, bottom: f64) -> Self {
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
        let top = place.text_top + f64::from(shown.top) - self.top;
        let width = written.layout().max_width().unwrap_or(shown.width);
        Some(LineArea {
            area: Rectangle::new(
                place.x + self.text_left(node),
                top as f32,
                width,
                shown.height,
            ),
            page: place.page,
            column: place.column,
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
            -paper.margin_left,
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
        if self.sheet.paper().is_none() {
            let above = self.blocks.above_text(node);
            return Some(LinePlace {
                x: 0.0,
                text_top: self.sheet.top_margin() + self.blocks.top_of(node)? + f64::from(above),
                page: None,
                column: 0,
            });
        }
        let index = self.blocks.unit_index(node)?;
        let unit = self.blocks.flow()?.units().get(index)?;
        let leaf = unit.text()?;
        let fragment = leaf.fragment_of(line)?;
        self.fragment_place(leaf, fragment, unit.page_of(fragment))
    }

    fn fragment_place(
        &self,
        leaf: &Leaf,
        fragment: &crate::flow::Fragment,
        page: u32,
    ) -> Option<LinePlace> {
        let paper = self.sheet.paper()?;
        let y = fragment.y - leaf.lines.top(fragment.first_line);
        Some(LinePlace {
            x: f32::from(fragment.column) * paper.column_stride(fragment.columns),
            text_top: paper.text_top(page) + f64::from(y),
            page: Some(page),
            column: fragment.column,
        })
    }

    pub(crate) fn visible_pages(&self) -> RangeInclusive<u32> {
        let (Some(paper), Some(flow)) = (self.sheet.paper(), self.blocks.flow()) else {
            return RangeInclusive::new(1, 0);
        };
        let count = flow.page_count();
        paper.page_at(self.top, count)..=paper.page_at(self.top + self.view_height, count)
    }

    pub(crate) fn visible(&self) -> Vec<Shown> {
        let (top, bottom) = (self.top, self.top + self.view_height);
        let shown = if self.sheet.paper().is_some() {
            self.visible_pages()
                .flat_map(|page| self.shown_on_page(page))
                .collect()
        } else {
            self.shown_between(top, bottom)
        };
        shown
            .into_iter()
            .map(|shown| shown.clipped(top, bottom))
            .filter(|shown| !shown.lines.is_empty())
            .collect()
    }

    fn shown_between(&self, top: f64, bottom: f64) -> Vec<Shown> {
        let margin = self.sheet.top_margin();
        let first = self.blocks.path_at(top - margin);
        std::iter::successors(first, |path| self.blocks.following(path.clone()))
            .take_while(|path| margin + self.blocks.top_at(path) < bottom)
            .filter_map(|path| {
                let node = self.blocks.leaf(&path)?;
                let written = self.blocks.written(node)?.clone();
                let above = f64::from(self.blocks.above_text(node));
                Some(Shown {
                    node,
                    lines: 0..written.layout().lines().len(),
                    left: self.text_left(node),
                    written,
                    text_top: margin + self.blocks.top_at(&path) + above,
                })
            })
            .collect()
    }

    fn shown_on_page(&self, page: u32) -> Vec<Shown> {
        self.blocks
            .flow()
            .into_iter()
            .flat_map(|flow| flow.on_page(page))
            .filter_map(|(_, leaf, index)| {
                let written = self.blocks.written(leaf.id)?.clone();
                let place = self.fragment_place(leaf, &leaf.fragments[index], page)?;
                Some(Shown {
                    node: leaf.id,
                    lines: leaf.lines_of(index),
                    left: place.x + self.text_left(leaf.id),
                    written,
                    text_top: place.text_top,
                })
            })
            .collect()
    }

    pub(crate) fn hit_on_page(&mut self, point: Point) -> Option<Position> {
        loop {
            let y = self.top + f64::from(point.y);
            let page = self
                .sheet
                .paper()?
                .page_at(y, self.blocks.flow()?.page_count());
            if !self.lay_out_pages(page..=page) {
                return self.hit_on_ready_page(page, point.x, y);
            }
            self.show();
        }
    }

    fn hit_on_ready_page(&self, page: u32, x: f32, y: f64) -> Option<Position> {
        let paper = self.sheet.paper()?;
        let on_page = (y - paper.text_top(page)) as f32;
        let fragments: Vec<_> = self.blocks.flow()?.on_page(page).collect();
        let place = |entry: &(usize, &Leaf, usize)| entry.1.fragments[entry.2];
        let first = place(fragments.first()?);
        let row = fragments
            .iter()
            .map(place)
            .rfind(|fragment| fragment.row_top <= on_page)
            .unwrap_or(first);
        let stride = paper.column_stride(row.columns);
        let column = ((x + paper.column_gap / 2.0) / stride).floor();
        let column = column.clamp(0.0, f32::from(row.columns - 1)) as u8;
        let in_row = || {
            fragments
                .iter()
                .filter(|entry| place(entry).row_top == row.row_top)
        };
        let (_, leaf, index) = in_row()
            .rfind(|entry| {
                let fragment = place(entry);
                fragment.column < column || (fragment.column == column && fragment.y <= on_page)
            })
            .or_else(|| in_row().next())?;
        let fragment = &leaf.fragments[*index];
        let shift = fragment.y - leaf.lines.top(fragment.first_line);
        let is_reached =
            |line: &usize| fragment.column < column || shift + leaf.lines.top(*line) <= on_page;
        let lines = leaf.lines_of(*index);
        let line = lines.clone().rev().find(is_reached).unwrap_or(lines.start);
        let written = self.blocks.written(leaf.id)?;
        let left = self.text_left(leaf.id) + self.fragment_place(leaf, fragment, page)?.x;
        let shown = written.layout().hit_test_line(line, x - left);
        Some(Position {
            node: leaf.id,
            offset: written.document_offset(shown),
        })
    }
}
