use crate::document_layout::DocumentLayout;
use crate::frame::{FrameRequest, PixelGrid, outline_of};
use crate::palette::Backdrop;
use crate::places::Shown;
use scribe_scene::{Fill, Frame, Layer, Rectangle};

const THICKNESS: f32 = 1.0;
const OUTLINE: f32 = 2.0;

impl Shown {
    fn room_of_line(&self) -> Option<Rectangle> {
        let layout = self.written.layout();
        let width = layout.max_width().filter(|_| self.written.is_line())?;
        Some(Rectangle::new(0.0, 0.0, width, layout.height()))
    }
}

pub(crate) fn draw_line(
    frame: &mut Frame,
    grid: &PixelGrid,
    layer: Layer,
    shown: &Shown,
    backdrop: &Backdrop,
) {
    let Some(room) = shown.room_of_line() else {
        return;
    };
    let middle = room.y + (room.height - THICKNESS) / 2.0;
    let line = Rectangle::new(room.x, middle, room.width, THICKNESS);
    frame.layer_mut(layer).fills.push(Fill {
        area: grid.stroke(shown, line),
        color: backdrop.line(),
    });
}

impl DocumentLayout {
    pub(crate) fn mark_lines(
        &self,
        frame: &mut Frame,
        grid: &PixelGrid,
        request: &FrameRequest<'_>,
        visible: &[Shown],
    ) {
        let caret = request.overlays.caret.map(|caret| caret.position);
        let selection = request.overlays.selection;
        let chosen = match selection.filter(|selection| self.document.holds_selection(*selection)) {
            Some(selection) => selection.is_empty().then_some(selection.caret),
            None => caret,
        };
        let on_caret = visible
            .iter()
            .filter(|shown| chosen.is_some_and(|caret| caret.node == shown.node));
        for shown in on_caret {
            let Some(room) = shown.room_of_line() else {
                continue;
            };
            let area = grid.area(shown.place(room), shown.text_top);
            let edges = outline_of(area, grid.thickness(OUTLINE));
            let color = request.palette.caret;
            let fills = edges.map(|area| Fill { area, color });
            frame.layer_mut(Layer::Input).fills.extend(fills);
        }
    }
}

pub(crate) fn whole_line(shown: &Shown) -> Option<Rectangle> {
    shown.room_of_line().map(|room| shown.place(room))
}
