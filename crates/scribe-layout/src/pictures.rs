use crate::document_layout::DocumentLayout;
use crate::frame::{
    FrameRequest, PictureOf, PictureState, PixelGrid, outline_of, write_in_text, write_label,
};
use crate::palette::Palette;
use crate::places::{Shown, Things};
use crate::turned::TurnedText;
use crate::written::{ObjectKind, WrittenObject};
use scribe_core::{Alignment, Position, Selection};
use scribe_scene::{Color, Fill, Frame, Layer, Picture, Point, Rectangle, Turn};
use std::sync::Arc;

const EMPTY_PICTURE_OPACITY: f32 = 0.15;
const SELECTED_PICTURE_OPACITY: f32 = 0.4;
const OUTLINE: f32 = 2.0;
const HANDLE: f32 = 9.0;
const ROOM_FOR_ALL_HANDLES: f32 = 40.0;
const HANDLE_REACH: f32 = 7.0;
const GROWS_BOTH_WAYS: f32 = 2.0;
const PERCENT: f32 = 100.0;
const SMALLEST_SIDE: f32 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PictureHandle {
    pub corner: Point,
    pub is_on_the_right: bool,
    pub is_at_the_top: bool,
}

impl PictureHandle {
    fn is_at(&self, point: Point) -> bool {
        (self.corner.x - point.x).abs() <= HANDLE_REACH
            && (self.corner.y - point.y).abs() <= HANDLE_REACH
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GrabbedPicture {
    pub position: Position,
    pressed: f32,
    width: f32,
    growth: f32,
    one_percent: f32,
}

impl GrabbedPicture {
    pub fn percent_at(&self, point: Point) -> f32 {
        let width = self.width + (point.x - self.pressed) * self.growth;
        width.max(SMALLEST_SIDE) / self.one_percent
    }
}

fn handles_of(area: Rectangle) -> Vec<PictureHandle> {
    let handle = |x: f32, y: f32, is_on_the_right: bool| PictureHandle {
        corner: Point { x, y },
        is_on_the_right,
        is_at_the_top: y == area.y,
    };
    let last = handle(area.right(), area.bottom(), true);
    if area.width.min(area.height) < ROOM_FOR_ALL_HANDLES {
        return vec![last];
    }
    vec![
        handle(area.x, area.y, false),
        handle(area.right(), area.y, true),
        handle(area.x, area.bottom(), false),
        last,
    ]
}

impl DocumentLayout {
    pub fn set_missing_picture_text(&mut self, text: Arc<str>) {
        self.marginalia.say_of_missing_pictures(text);
        self.show();
    }

    pub fn picture_area(&mut self, position: Position) -> Option<Rectangle> {
        let written = self.paragraph(position.node)?;
        let object = written.object_at(position.offset)?;
        object.kind.asset()?;
        let area = written.place(object.area);
        let place = self.line_place(position.node, object.line)?;
        Some(Rectangle {
            x: place.x + self.blocks.left_of(position.node) + area.x,
            y: (place.text_top + f64::from(area.y) - self.top) as f32,
            ..area
        })
    }

    pub fn picture_at(&mut self, point: Point) -> Option<Position> {
        let node = self.hit_test(point)?.node;
        let written = self.paragraph(node)?;
        let offsets = written.objects().iter();
        let offsets: Vec<_> = offsets
            .map(|object| written.document_offset(object.offset))
            .collect();
        let mut positions = offsets.into_iter().map(|offset| Position { node, offset });
        positions.find(|position| {
            self.picture_area(*position).is_some_and(|area| {
                (area.x..area.right()).contains(&point.x)
                    && (area.y..area.bottom()).contains(&point.y)
            })
        })
    }

    pub fn picture_handles(&mut self, selection: Selection) -> Vec<PictureHandle> {
        let Some(position) = self.chosen_picture(selection) else {
            return Vec::new();
        };
        if self.blocks.turned_cell_of(position.node).is_some() {
            return Vec::new();
        }
        self.picture_area(position)
            .map_or_else(Vec::new, handles_of)
    }

    pub fn picture_handle_at(
        &mut self,
        selection: Selection,
        point: Point,
    ) -> Option<PictureHandle> {
        let mut handles = self.picture_handles(selection).into_iter();
        handles.find(|handle| handle.is_at(point))
    }

    pub fn grab_picture(&mut self, selection: Selection, point: Point) -> Option<GrabbedPicture> {
        let handle = self.picture_handle_at(selection, point)?;
        let position = self.chosen_picture(selection)?;
        let (width, one_percent) = self.picture_width(position)?;
        let node = self.document.node(position.node)?;
        let alignment = self.settings.styles.paragraph_of(node).alignment;
        let is_centered = node.text().is_none() && alignment == Alignment::Center;
        let direction = if handle.is_on_the_right { 1.0 } else { -1.0 };
        Some(GrabbedPicture {
            position,
            pressed: point.x,
            width,
            growth: direction * if is_centered { GROWS_BOTH_WAYS } else { 1.0 },
            one_percent,
        })
    }

    pub fn picture_percent(&mut self, position: Position) -> Option<f32> {
        let (width, one_percent) = self.picture_width(position)?;
        Some(width / one_percent)
    }

    fn picture_width(&mut self, position: Position) -> Option<(f32, f32)> {
        let written = self.paragraph(position.node)?;
        let object = written.object_at(position.offset)?;
        let ObjectKind::Picture { whole, .. } = object.kind else {
            return None;
        };
        let Rectangle { width, height, .. } = object.area;
        let shape = if written.is_picture() {
            1.0
        } else {
            width / height
        };
        Some((width, whole * shape / PERCENT))
    }

    fn chosen_picture(&self, selection: Selection) -> Option<Position> {
        if !self.document.holds_selection(selection) {
            return None;
        }
        let (start, end) = self.document.ordered(selection);
        let written = self.blocks.written(start.node)?;
        let length = if written.is_picture() { 0 } else { 1 };
        let covers_it = end.node == start.node && end.offset.0 == start.offset.0 + length;
        let object = written.object_at(start.offset).filter(|_| covers_it)?;
        object.kind.asset().map(|_| start)
    }

    pub fn visible_pictures(&self) -> Vec<Arc<str>> {
        let things = self.things_in_view();
        let own = self.shown(&things.own.pieces);
        let repeated = self.shown(&things.repeated.pieces);
        let mut assets: Vec<Arc<str>> = Vec::new();
        for object in own.iter().chain(&repeated).flat_map(Shown::objects) {
            let asset = object.kind.asset();
            let new = asset.filter(|asset| !assets.contains(asset)).cloned();
            assets.extend(new);
        }
        assets
    }

    pub(crate) fn draw_pictures(
        &self,
        frame: &mut Frame,
        grid: &PixelGrid,
        (palette, picture_of): (&Palette, PictureOf<'_>),
        (layer, shown): (Layer, &Shown),
    ) {
        for object in shown.objects() {
            let state = match &object.kind {
                ObjectKind::Picture { asset, .. } => picture_of(asset),
                ObjectKind::Unknown => PictureState::Loading,
                ObjectKind::Note { label, .. } => {
                    let color = self.backdrop_of(shown.node, palette).plain().text;
                    let label = (label.as_ref(), object.area);
                    write_in_text(frame, grid, (layer, shown), label, color);
                    continue;
                }
            };
            let placed = shown.place(object.area);
            let area = grid.area(placed, shown.text_top);
            if let PictureState::Ready(bitmap) = state {
                let turn = shown.written.turned().map_or(Turn::None, TurnedText::turn);
                let pictures = &mut frame.layer_mut(layer).pictures;
                pictures.push(Picture { bitmap, area, turn });
                continue;
            }
            let color = palette.line_numbers;
            frame.layer_mut(Layer::Shading).fills.push(Fill {
                area,
                color: color.with_alpha(EMPTY_PICTURE_OPACITY),
            });
            let label = self.marginalia.missing_picture(placed);
            let label = label.filter(|_| shown.written.is_picture());
            if let (PictureState::Missing, Some(label)) = (state, label) {
                let top = shown.text_top + f64::from(placed.y);
                write_label(frame, grid, layer, label, (placed.x, top), color);
            }
        }
    }

    pub(crate) fn mark_pictures(
        &self,
        frame: &mut Frame,
        grid: &PixelGrid,
        request: &FrameRequest<'_>,
        (things, visible): (&Things<'_>, &[Shown]),
    ) {
        let caret = request.overlays.caret;
        let selection = request.overlays.selection;
        let selection = selection.or_else(|| Some(Selection::at(caret?.position)));
        let Some(selection) = selection else {
            return;
        };
        let whole_cells = request.overlays.whole_cells;
        if self
            .selected_cell_areas(things, selection, whole_cells)
            .is_some()
        {
            return;
        }
        if let Some(chosen) = self.chosen_picture(selection) {
            let color = request.palette.caret;
            let shown = visible.iter().filter(|shown| shown.node == chosen.node);
            for shown in shown {
                let offset = shown.written.shown_offset(chosen.offset);
                let has_handles = shown.written.turned().is_none();
                for object in shown.objects().filter(|object| object.offset == offset) {
                    let area = grid.area(shown.place(object.area), shown.text_top);
                    outline(frame, grid, area, (color, has_handles));
                }
            }
            return;
        }
        let color = request
            .palette
            .selection
            .with_alpha(SELECTED_PICTURE_OPACITY);
        for (shown, range, _) in self.selected_in(visible, selection) {
            let is_selected = |object: &&WrittenObject| {
                let offset = shown.written.document_offset(object.offset);
                object.kind.asset().is_some()
                    && (shown.written.is_picture() || range.contains(&offset))
            };
            let fills = shown.objects().filter(is_selected).map(|object| Fill {
                area: grid.area(shown.place(object.area), shown.text_top),
                color,
            });
            frame.layer_mut(Layer::Input).fills.extend(fills);
        }
    }
}

fn outline(
    frame: &mut Frame,
    grid: &PixelGrid,
    area: Rectangle,
    (color, has_handles): (Color, bool),
) {
    let fills = &mut frame.layer_mut(Layer::Input).fills;
    let edges = outline_of(area, grid.thickness(OUTLINE));
    fills.extend(edges.map(|area| Fill { area, color }));
    if has_handles {
        fills.extend(handles_of(area).into_iter().map(|handle| {
            let side = grid.thickness(HANDLE);
            let corner = handle.corner;
            let (left, top) = (corner.x - side / 2.0, corner.y - side / 2.0);
            Fill {
                area: Rectangle::new(left, top, side, side),
                color,
            }
        }));
    }
}
