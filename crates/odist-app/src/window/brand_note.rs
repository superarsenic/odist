use gpui::{
    App, Bounds, Hsla, IntoElement, Pixels, Point, SharedString, Styled, TextRun,
    TransformationMatrix, Window, canvas, point, px, size,
};

const HEIGHT: f32 = 16.0;
const CAPITAL: f32 = 9.0;

struct Drawing {
    path: &'static str,
    widths: f32,
    below: f32,
    width_in_letters: f32,
}

const NOTE: Drawing = Drawing {
    path: "brand/note.svg",
    widths: 1.0,
    below: 3.0,
    width_in_letters: 1.1,
};
const NAME: Drawing = Drawing {
    path: "brand/name.svg",
    widths: 3.0,
    below: 2.0,
    width_in_letters: 3.05,
};

pub fn brand_note(font_size: Pixels, color: Hsla) -> impl IntoElement {
    beside_text(&NOTE, font_size, color)
}

pub fn brand_name(font_size: Pixels, color: Hsla) -> impl IntoElement {
    beside_text(&NAME, font_size, color)
}

fn beside_text(drawing: &'static Drawing, font_size: Pixels, color: Hsla) -> impl IntoElement {
    canvas(
        |bounds, window, _| place_beside_text(drawing, bounds, window),
        move |_, place, window, cx: &mut App| {
            let whole = TransformationMatrix::unit();
            let _ = window.paint_svg(place, drawing.path.into(), None, whole, color, cx);
        },
    )
    .flex_none()
    .w(font_size * drawing.width_in_letters)
    .h(font_size)
}

fn place_beside_text(drawing: &Drawing, bounds: Bounds<Pixels>, window: &Window) -> Bounds<Pixels> {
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
    on_the_line(drawing, foot, capital, window.scale_factor())
}

fn on_the_line(
    drawing: &Drawing,
    foot: Point<Pixels>,
    capital: Pixels,
    scale: f32,
) -> Bounds<Pixels> {
    let pixels = f32::from(capital) * scale * HEIGHT / CAPITAL;
    let height = px(pixels.round().max(1.0) / scale);
    let width = height * drawing.widths;
    let below = height * (drawing.below / HEIGHT);
    let corner = point(foot.x - width / 2.0, foot.y + below - height);
    Bounds::new(corner, size(width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn top_and_bottom(note: Bounds<Pixels>) -> [f32; 2] {
        let pixel = note.size.height / HEIGHT;
        let bottom = note.bottom() - pixel * NOTE.below;
        [bottom - pixel * CAPITAL, bottom].map(f32::from)
    }

    #[test]
    fn the_note_is_as_high_as_a_capital_letter_and_stands_on_the_line() {
        let foot = point(px(20.0), px(30.0));
        for capital in [9.1, 9.3] {
            for scale in [1.0, 2.0] {
                let [top, bottom] = top_and_bottom(on_the_line(&NOTE, foot, px(capital), scale));
                assert!((bottom - 30.0).abs() < 0.01, "{bottom}");
                assert!((top - (30.0 - capital)).abs() < 0.5, "{top}");
            }
        }
    }

    #[test]
    fn the_name_stands_on_the_line_of_the_text_too() {
        let foot = point(px(30.0), px(30.0));
        let name = on_the_line(&NAME, foot, px(9.1), 1.0);
        assert_eq!(name.size, size(px(48.0), px(16.0)));
        assert_eq!(name.bottom() - px(2.0), foot.y);
        assert_eq!(name.center().x, foot.x);
    }

    #[test]
    fn a_font_without_capitals_still_gets_a_frame() {
        let note = on_the_line(&NOTE, point(px(20.0), px(30.0)), px(0.0), 1.0);
        assert_eq!(note.size, size(px(1.0), px(1.0)));
    }
}
