use crate::document_layout::DocumentLayout;
use crate::written::WrittenParagraph;
use odist_core::{CharOffset, Id, Position, Selection};
use odist_scene::{Point, Rectangle};
use odist_text::CaretRect;

pub(crate) const CARET_WIDTH: f32 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Anchor {
    node: Id,
    offset: CharOffset,
    distance: f64,
}

impl DocumentLayout {
    pub fn top(&self) -> f64 {
        self.top
    }

    pub fn content_height(&self) -> f64 {
        match (self.sheet.paper(), self.blocks.flow()) {
            (Some(paper), Some(flow)) => paper.height_of_pages(flow.page_count()),
            _ => self.blocks.height() + 2.0 * self.sheet.top_margin(),
        }
    }

    pub fn position_at(&self, height: f64) -> Option<Position> {
        let anchor = self.anchor_at(height.clamp(0.0, self.content_height()))?;
        let written = self.blocks.written(anchor.node);
        Some(Position {
            node: anchor.node,
            offset: written.map_or(CharOffset(0), |written| {
                written.document_offset(anchor.offset)
            }),
        })
    }

    pub fn view_height(&self) -> f64 {
        self.view_height
    }

    pub fn set_view_height(&mut self, height: f32) {
        self.view_height = f64::from(height);
        self.show();
    }

    pub fn scroll_by(&mut self, distance: f64) {
        self.show_moved_by(distance);
    }

    pub fn scroll_to(&mut self, top: f64) {
        self.anchor = self.anchor_at(top.clamp(0.0, self.furthest_top()));
        self.show();
    }

    pub fn reveal(&mut self, position: Position, above: f32, below: f32) {
        let Some(caret) = self.caret_rectangle(position) else {
            return;
        };
        let room = self.view_height - f64::from(below);
        let (caret_top, caret_bottom) = (f64::from(caret.y), f64::from(caret.bottom()));
        let from_top = if caret_top < f64::from(above) {
            f64::from(above)
        } else if caret_bottom > room {
            (room - f64::from(caret.height)).max(f64::from(above))
        } else {
            return;
        };
        self.place_in_view(position, from_top);
    }

    pub fn centre(&mut self, position: Position) {
        if let Some(caret) = self.caret_rectangle(position) {
            self.place_in_view(position, (self.view_height - f64::from(caret.height)) / 2.0);
        }
    }

    fn place_in_view(&mut self, position: Position, from_top: f64) {
        let Some(written) = self.paragraph(position.node) else {
            return;
        };
        self.anchor = Some(Anchor {
            node: position.node,
            offset: written.shown_offset(position.offset),
            distance: -from_top,
        });
        self.show();
    }

    pub(crate) fn furthest_top(&self) -> f64 {
        (self.content_height() - self.view_height).max(0.0)
    }

    pub(crate) fn show(&mut self) {
        self.show_moved_by(0.0);
    }

    fn show_moved_by(&mut self, distance: f64) {
        let previous_top = self.top;
        loop {
            self.settle();
            let anchored = self.anchor.and_then(|anchor| self.top_of_anchor(anchor));
            let wanted = anchored.unwrap_or(previous_top) + distance;
            self.top = wanted.clamp(0.0, self.furthest_top());
            if !self.lay_out_visible() {
                break;
            }
        }
        self.anchor = self.anchor_at(self.top);
        self.prepare_marginalia();
    }

    fn settle(&mut self) {
        self.blocks.settle();
        if let Some(paper) = self.sheet.paper() {
            self.blocks.settle_flow(paper.column_height());
        }
    }

    fn top_of_anchor(&self, anchor: Anchor) -> Option<f64> {
        let (line, line_top) = self
            .blocks
            .written(anchor.node)
            .map_or((0, 0.0), |written| {
                let layout = written.layout();
                let offset = anchor.offset.min(layout.len());
                let line = layout.line_at(offset);
                (line, height_in(written, offset, line))
            });
        let text_top = self.line_place(anchor.node, line)?.text_top;
        Some(text_top + f64::from(line_top) + anchor.distance)
    }

    fn anchor_at(&self, top: f64) -> Option<Anchor> {
        if self.sheet.paper().is_some() {
            return self.anchor_on_page(top);
        }
        let margin = self.sheet.top_margin();
        let leaf = self.blocks.leaf_at(f32::NEG_INFINITY, top - margin)?;
        let node = leaf.id;
        let above = f64::from(self.blocks.above_text(node));
        let block = margin + leaf.top + above;
        let Some(written) = self.blocks.written(node) else {
            return Some(Anchor {
                node,
                offset: CharOffset(0),
                distance: top - block,
            });
        };
        if written.turned().is_some() {
            return Some(anchor_in_turned(written, node, top - block));
        }
        let inside = (top - block) as f32;
        let lines = written.layout().lines();
        let reached = lines.partition_point(|line| line.bottom() <= inside);
        let line = &lines[reached.min(lines.len() - 1)];
        Some(Anchor {
            node,
            offset: line.start,
            distance: top - block - f64::from(line.top),
        })
    }

    fn anchor_on_page(&self, top: f64) -> Option<Anchor> {
        let paper = self.sheet.paper()?;
        let flow = self.blocks.flow()?;
        let from_page = *paper.pages_at(top, flow.page_count()).start();
        let mut nearest = None;
        for page in from_page..flow.page_count() {
            for piece in self.things_on_pages(page..=page).own.pieces {
                let written = self.blocks.written(piece.id);
                let turned = written.and_then(|written| Some((written, written.turned()?)));
                if let Some((written, turned)) = turned {
                    let distance = top - piece.text_top;
                    nearest = Some(anchor_in_turned(written, piece.id, distance));
                    if distance < f64::from(turned.length()) {
                        return nearest;
                    }
                    continue;
                }
                let Some(tops) = self.blocks.lines_of(piece.id) else {
                    continue;
                };
                let at = |line: usize| piece.text_top + f64::from(tops.top(line));
                let lines = piece.lines;
                let reached = lines.clone().find(|line| at(line + 1) > top);
                let line = reached.unwrap_or(lines.end.max(1) - 1);
                let shown = written.and_then(|written| written.layout().lines().get(line));
                let line_top = f64::from(shown.map_or(0.0, |line| line.top));
                nearest = Some(Anchor {
                    node: piece.id,
                    offset: shown.map_or(CharOffset(0), |line| line.start),
                    distance: top - piece.text_top - line_top,
                });
                if reached.is_some() {
                    return nearest;
                }
            }
        }
        nearest
    }

    pub(crate) fn caret_offset(&self, position: Position) -> Option<CharOffset> {
        let written = self.blocks.written(position.node)?;
        let composition = self
            .composition
            .as_ref()
            .filter(|shown| shown.position == position);
        let offset = match composition {
            Some(shown) => CharOffset(position.offset.0 + shown.caret),
            None => written.shown_offset(position.offset),
        };
        Some(offset.min(written.layout().len()))
    }

    pub(crate) fn caret_in_text(&self, position: Position) -> Option<CaretRect> {
        let layout = self.blocks.written(position.node)?.layout();
        Some(layout.caret(self.caret_offset(position)?))
    }

    pub fn caret_rectangle(&mut self, position: Position) -> Option<Rectangle> {
        let written = self.paragraph(position.node)?;
        let caret = self.caret_in_text(position)?;
        let inside = written.place(Rectangle::new(
            caret.x,
            caret.top,
            CARET_WIDTH,
            caret.height,
        ));
        let place = self.line_place(position.node, self.line_of_caret(position)?)?;
        let top = place.text_top - self.top;
        Some(Rectangle {
            x: place.x + self.blocks.left_of(position.node) + inside.x,
            y: top as f32 + inside.y,
            ..inside
        })
    }

    pub fn hit_test(&mut self, point: Point) -> Option<Position> {
        if self.sheet.paper().is_some() {
            return self.hit_on_page(point);
        }
        let (node, y) = loop {
            let y = self.top + f64::from(point.y);
            let leaf = self.blocks.leaf_at(point.x, y - self.sheet.top_margin())?;
            let node = leaf.id;
            if !self.blocks.is_stale(node) {
                break (node, y);
            }
            self.paragraph(node)?;
        };
        let written = self.blocks.written(node)?;
        let inside = written.locate(Point {
            x: point.x - self.blocks.left_of(node),
            y: (y - self.line_place(node, 0)?.text_top) as f32,
        });
        let shown = written.layout().hit_test(inside);
        Some(Position {
            node,
            offset: written.document_offset(shown),
        })
    }

    pub fn selection_rectangles(&self, selection: Selection) -> Vec<Rectangle> {
        let things = self.things_in_view().own;
        if let Some(cells) = self.selected_cell_areas(&things, selection, false) {
            return cells.iter().map(|area| area.seen_from(self.top)).collect();
        }
        let shown = self.shown(&things.pieces);
        self.selected_in(&shown, selection)
            .into_iter()
            .flat_map(|(shown, range, continues)| {
                shown
                    .rectangles(range, continues)
                    .into_iter()
                    .map(move |area| {
                        let top = shown.text_top - self.top + f64::from(area.y);
                        Rectangle {
                            y: top as f32,
                            ..area
                        }
                    })
            })
            .collect()
    }
}

fn height_in(written: &WrittenParagraph, offset: CharOffset, line: usize) -> f32 {
    let layout = written.layout();
    if written.turned().is_none() {
        return layout.lines()[line].top;
    }
    let caret = layout.caret(offset);
    let area = Rectangle::new(caret.x, caret.top, CARET_WIDTH, caret.height);
    written.place(area).y
}

fn anchor_in_turned(written: &WrittenParagraph, node: Id, distance: f64) -> Anchor {
    let offset = CharOffset(0);
    Anchor {
        node,
        offset,
        distance: distance - f64::from(height_in(written, offset, 0)),
    }
}
