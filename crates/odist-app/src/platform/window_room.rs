use gpui::{Bounds, Decorations, Pixels, Point, Size, Window, px};
use gpui_component::window_paddings;

const BORDER: Pixels = px(1.0);

pub fn frame_of(window: &Window) -> Bounds<Pixels> {
    let whole = Bounds::new(Point::default(), window.viewport_size());
    let Decorations::Client { tiling } = window.window_decorations() else {
        return whole;
    };
    let mut around = window_paddings(window);
    for (is_tiled, side) in [
        (tiling.top, &mut around.top),
        (tiling.bottom, &mut around.bottom),
        (tiling.left, &mut around.left),
        (tiling.right, &mut around.right),
    ] {
        if !is_tiled {
            *side += BORDER;
        }
    }
    let size = Size {
        width: whole.size.width - around.left - around.right,
        height: whole.size.height - around.top - around.bottom,
    };
    Bounds::new(Point::new(around.left, around.top), size)
}

pub fn room_in(window: &Window) -> Size<Pixels> {
    frame_of(window).size
}
