use crate::pictures::{ImportedPicture, picture_of_pixels};

type Color = [u8; 3];

const START: Color = [0x2b, 0x2d, 0x6e];
const MIDDLE: Color = [0xc4, 0x56, 0x7c];
const END: Color = [0xf7, 0xb8, 0x6c];
const OPAQUE: u8 = u8::MAX;

pub(crate) fn gradient(width: u32, height: u32) -> Option<ImportedPicture> {
    let rows = 0..height;
    let pixels = rows.flat_map(|y| (0..width).map(move |x| (x, y)));
    let colors = pixels.flat_map(|(x, y)| {
        let along = (share(x, width) + share(y, height)) / 2.0;
        let [red, green, blue] = color_at(along);
        [red, green, blue, OPAQUE]
    });
    picture_of_pixels(width, height, colors.collect())
}

fn share(place: u32, length: u32) -> f64 {
    f64::from(place) / f64::from(length.saturating_sub(1).max(1))
}

fn color_at(along: f64) -> Color {
    if along < 0.5 {
        mixed(START, MIDDLE, along * 2.0)
    } else {
        mixed(MIDDLE, END, along * 2.0 - 1.0)
    }
}

fn mixed(from: Color, to: Color, share: f64) -> Color {
    std::array::from_fn(|channel| {
        let [from, to] = [from[channel], to[channel]].map(f64::from);
        (from + (to - from) * share).round() as u8
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decoded;

    #[test]
    fn a_gradient_runs_from_corner_to_corner() {
        let drawn = gradient(31, 21).unwrap();
        let picture = decoded(&drawn.asset).unwrap();
        assert_eq!((picture.width, picture.height), (31, 21));
        let pixels: Vec<&[u8]> = picture.rgba.chunks(4).collect();
        let opaque = |[red, green, blue]: Color| [red, green, blue, OPAQUE];
        assert_eq!(pixels[0], opaque(START));
        assert_eq!(pixels[10 * 31 + 15], opaque(MIDDLE));
        assert_eq!(pixels[21 * 31 - 1], opaque(END));
    }

    #[test]
    fn a_single_pixel_is_a_gradient_too() {
        assert!(gradient(1, 1).is_some());
        assert!(gradient(0, 5).is_none());
    }
}
