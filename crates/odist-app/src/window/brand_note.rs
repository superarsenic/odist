use gpui::{
    App, Bounds, Hsla, IntoElement, Pixels, Point, SharedString, Styled, TextRun,
    TransformationMatrix, Window, canvas, point, px, size,
};

const DRAWING: &str = "brand/note.svg";
const PIXELS_OF_DRAWING: f32 = 16.0;
const PIXELS_OF_NOTE: f32 = 9.0;
const PIXELS_BELOW_NOTE: f32 = 3.0;
const WIDTH_IN_LETTERS: f32 = 1.1;

pub fn brand_note(font_size: Pixels, color: Hsla) -> impl IntoElement {
    canvas(
        |bounds, window, _| place_beside_text(bounds, window),
        move |_, place, window, cx: &mut App| {
            let whole = TransformationMatrix::unit();
            let _ = window.paint_svg(place, DRAWING.into(), None, whole, color, cx);
        },
    )
    .flex_none()
    .w(font_size * WIDTH_IN_LETTERS)
    .h(font_size)
}

fn place_beside_text(bounds: Bounds<Pixels>, window: &Window) -> Bounds<Pixels> {
    let style = window.text_style();
    let font_size = style.font_size.to_pixels(window.rem_size());
    let letter = SharedString::from("O");
    let run = TextRun {
        len: letter.len(),
        font: style.font(),
        color: style.color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let text = window.text_system();
    let line = text.shape_line(letter, font_size, &[run], None);
    let capital = text.cap_height(text.resolve_font(&style.font()), font_size);
    let baseline = bounds.center().y + (line.ascent - line.descent) / 2.0;
    let foot = point(bounds.center().x, window.pixel_snap(baseline));
    note_on(foot, capital, window.scale_factor())
}

fn note_on(foot: Point<Pixels>, capital: Pixels, scale: f32) -> Bounds<Pixels> {
    let pixels = f32::from(capital) * scale * PIXELS_OF_DRAWING / PIXELS_OF_NOTE;
    let side = px(pixels.round().max(1.0) / scale);
    let below = side * (PIXELS_BELOW_NOTE / PIXELS_OF_DRAWING);
    let corner = point(foot.x - side / 2.0, foot.y + below - side);
    Bounds::new(corner, size(side, side))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn top_and_bottom(note: Bounds<Pixels>) -> [f32; 2] {
        let pixel = note.size.height / PIXELS_OF_DRAWING;
        let bottom = note.bottom() - pixel * PIXELS_BELOW_NOTE;
        [bottom - pixel * PIXELS_OF_NOTE, bottom].map(f32::from)
    }

    #[test]
    fn the_note_is_as_high_as_a_capital_letter_and_stands_on_the_line() {
        let foot = point(px(20.0), px(30.0));
        for capital in [9.1, 9.3] {
            for scale in [1.0, 2.0] {
                let [top, bottom] = top_and_bottom(note_on(foot, px(capital), scale));
                assert!((bottom - 30.0).abs() < 0.01, "{bottom}");
                assert!((top - (30.0 - capital)).abs() < 0.5, "{top}");
            }
        }
    }

    #[test]
    fn a_font_without_capitals_still_gets_a_frame() {
        let note = note_on(point(px(20.0), px(30.0)), px(0.0), 1.0);
        assert_eq!(note.size, size(px(1.0), px(1.0)));
    }
}
