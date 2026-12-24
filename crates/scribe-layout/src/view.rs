use crate::document_layout::DocumentLayout;
use scribe_core::{CharOffset, Id, Position, Selection};
use scribe_scene::{Point, Rectangle};
use scribe_text::CaretRect;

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
        self.blocks.height() + 2.0 * self.sheet.top_margin()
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

    fn furthest_top(&self) -> f64 {
        (self.content_height() - self.view_height).max(0.0)
    }

    pub(crate) fn show(&mut self) {
        self.show_moved_by(0.0);
    }

    fn show_moved_by(&mut self, distance: f64) {
        let previous_top = self.top;
        loop {
            self.blocks.settle();
            let anchored = self.anchor.and_then(|anchor| self.top_of_anchor(anchor));
            let wanted = anchored.unwrap_or(previous_top) + distance;
            self.top = wanted.clamp(0.0, self.furthest_top());
            let margin = self.sheet.top_margin();
            let (from, to) = (self.top - margin, self.top + self.view_height - margin);
            if !self.lay_out_between(from, to) {
                break;
            }
        }
        self.anchor = self.anchor_at(self.top);
    }

    fn top_of_anchor(&self, anchor: Anchor) -> Option<f64> {
        let block = self.sheet.top_margin() + self.blocks.top_of(anchor.node)?;
        let line = self.blocks.written(anchor.node).map_or(0.0, |written| {
            let layout = written.layout();
            let line = layout.line_at(anchor.offset.min(layout.len()));
            written.space_before() + layout.lines()[line].top
        });
        Some(block + f64::from(line) + anchor.distance)
    }

    fn anchor_at(&self, top: f64) -> Option<Anchor> {
        let path = self.blocks.path_at(top - self.sheet.top_margin())?;
        let node = self.blocks.leaf(&path)?;
        let block = self.sheet.top_margin() + self.blocks.top_at(&path);
        let Some(written) = self.blocks.written(node) else {
            return Some(Anchor {
                node,
                offset: CharOffset(0),
                distance: top - block,
            });
        };
        let inside = (top - block) as f32 - written.space_before();
        let lines = written.layout().lines();
        let reached = lines.partition_point(|line| line.bottom() <= inside);
        let line = &lines[reached.min(lines.len() - 1)];
        Some(Anchor {
            node,
            offset: line.start,
            distance: top - block - f64::from(written.space_before() + line.top),
        })
    }

    pub(crate) fn text_top(&self, id: Id) -> Option<f64> {
        let space = self.blocks.written(id)?.space_before();
        Some(self.sheet.top_margin() + self.blocks.top_of(id)? + f64::from(space))
    }

    pub(crate) fn caret_in_text(&self, position: Position) -> Option<CaretRect> {
        let written = self.blocks.written(position.node)?;
        let composition = self
            .composition
            .as_ref()
            .filter(|shown| shown.position == position);
        let offset = match composition {
            Some(shown) => CharOffset(position.offset.0 + shown.caret),
            None => written.shown_offset(position.offset),
        };
        let layout = written.layout();
        Some(layout.caret(offset.min(layout.len())))
    }

    pub fn caret_rectangle(&mut self, position: Position) -> Option<Rectangle> {
        let left = self.paragraph(position.node)?.left();
        let caret = self.caret_in_text(position)?;
        let top = self.text_top(position.node)? - self.top;
        Some(Rectangle::new(
            left + caret.x,
            top as f32 + caret.top,
            CARET_WIDTH,
            caret.height,
        ))
    }

    pub fn hit_test(&mut self, point: Point) -> Option<Position> {
        let (node, y) = loop {
            let y = self.top + f64::from(point.y);
            let path = self.blocks.path_at(y - self.sheet.top_margin())?;
            let node = self.blocks.leaf(&path)?;
            if !self.blocks.is_stale(node) {
                break (node, y);
            }
            self.paragraph(node)?;
        };
        let written = self.blocks.written(node)?;
        let inside = Point {
            x: point.x - written.left(),
            y: (y - self.text_top(node)?) as f32,
        };
        let shown = written.layout().hit_test(inside);
        Some(Position {
            node,
            offset: written.document_offset(shown),
        })
    }

    pub fn selection_rectangles(&self, selection: Selection) -> Vec<Rectangle> {
        let shown = self.visible();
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
