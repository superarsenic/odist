use crate::document_layout::DocumentLayout;
use crate::frame::{FrameRequest, PictureState, PixelGrid, outline_of, write_label};
use crate::places::{Shown, Things};
use crate::turned::TurnedText;
use scribe_core::{Id, Selection};
use scribe_scene::{Color, Fill, Frame, Layer, Picture, Point, Rectangle, Turn};
use std::sync::Arc;

const EMPTY_PICTURE_OPACITY: f32 = 0.15;
const SELECTED_PICTURE_OPACITY: f32 = 0.4;
const OUTLINE: f32 = 2.0;
const HANDLE: f32 = 9.0;
const ROOM_FOR_ALL_HANDLES: f32 = 40.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PictureHandle {
    pub corner: Point,
    pub is_on_the_right: bool,
}

fn handles_of(area: Rectangle) -> Vec<PictureHandle> {
    let handle = |x: f32, y: f32, is_on_the_right: bool| PictureHandle {
        corner: Point { x, y },
        is_on_the_right,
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
        self.marginalia.missing_picture_text = Some(text);
        self.marginalia.missing_picture = None;
        self.show();
    }

    pub fn picture_area(&mut self, node: Id) -> Option<Rectangle> {
        let written = self.paragraph(node)?;
        let area = written.place(written.picture()?.area);
        let place = self.line_place(node, 0)?;
        Some(Rectangle {
            x: place.x + self.blocks.left_of(node) + area.x,
            y: (place.text_top + f64::from(area.y) - self.top) as f32,
            ..area
        })
    }

    pub fn picture_at(&mut self, point: Point) -> Option<Id> {
        let node = self.hit_test(point)?.node;
        let area = self.picture_area(node)?;
        let is_inside =
            (area.x..area.right()).contains(&point.x) && (area.y..area.bottom()).contains(&point.y);
        is_inside.then_some(node)
    }

    pub fn picture_handles(&mut self, selection: Selection) -> Vec<PictureHandle> {
        let node = selection.caret.node;
        let is_turned = self.blocks.turned_cell_of(node).is_some();
        if !selection.is_empty() || is_turned {
            return Vec::new();
        }
        self.picture_area(node).map_or_else(Vec::new, handles_of)
    }

    pub fn visible_pictures(&self) -> Vec<Arc<str>> {
        let things = self.things_in_view();
        let own = self.shown(&things.own.pieces);
        let repeated = self.shown(&things.repeated.pieces);
        let mut assets: Vec<Arc<str>> = Vec::new();
        for shown in own.iter().chain(&repeated) {
            let asset = shown.written.picture().map(|picture| &picture.asset);
            let new = asset.filter(|asset| !assets.contains(asset)).cloned();
            assets.extend(new);
        }
        assets
    }

    pub(crate) fn draw_pictures(
        &self,
        frame: &mut Frame,
        grid: &PixelGrid,
        request: &FrameRequest<'_>,
        layer: Layer,
        shown: &Shown,
    ) {
        let Some(picture) = shown.written.picture() else {
            return;
        };
        let state = request
            .overlays
            .pictures
            .map_or(PictureState::Loading, |picture_of| {
                picture_of(&picture.asset)
            });
        let placed = shown.place(picture.area);
        let area = grid.area(placed, shown.text_top);
        if let PictureState::Ready(bitmap) = state {
            let turn = shown.written.turned().map_or(Turn::None, TurnedText::turn);
            let pictures = &mut frame.layer_mut(layer).pictures;
            pictures.push(Picture { bitmap, area, turn });
            return;
        }
        let color = request.palette.line_numbers;
        frame.layer_mut(Layer::Shading).fills.push(Fill {
            area,
            color: color.with_alpha(EMPTY_PICTURE_OPACITY),
        });
        let label = self.marginalia.missing_picture.as_ref();
        if let (PictureState::Missing, Some(label)) = (state, label) {
            let top = shown.text_top + f64::from(placed.y);
            write_label(frame, grid, layer, label, (placed.x, top), color);
        }
    }

    pub(crate) fn mark_pictures(
        &self,
        frame: &mut Frame,
        grid: &PixelGrid,
        request: &FrameRequest<'_>,
        (things, visible): (&Things<'_>, &[Shown]),
    ) {
        let selection = request.overlays.selection;
        if let Some(selection) = selection.filter(|selection| !selection.is_empty()) {
            if self.selected_cell_areas(things, selection).is_some() {
                return;
            }
            let color = request.palette.selection;
            let selected = self.selected_in(visible, selection).into_iter();
            let fills = selected.filter_map(|(shown, _, _)| {
                Some(Fill {
                    area: area_of(grid, shown)?,
                    color: color.with_alpha(SELECTED_PICTURE_OPACITY),
                })
            });
            frame.layer_mut(Layer::Input).fills.extend(fills);
            return;
        }
        let Some(caret) = request.overlays.caret else {
            return;
        };
        let chosen = visible
            .iter()
            .find(|shown| shown.node == caret.position.node);
        let outlined = chosen.and_then(|shown| Some((shown, area_of(grid, shown)?)));
        if let Some((shown, area)) = outlined {
            let color = request.palette.caret;
            let has_handles = shown.written.turned().is_none();
            outline(frame, grid, area, (color, has_handles));
        }
    }
}

fn area_of(grid: &PixelGrid, shown: &Shown) -> Option<Rectangle> {
    let picture = shown.written.picture()?;
    Some(grid.area(shown.place(picture.area), shown.text_top))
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
