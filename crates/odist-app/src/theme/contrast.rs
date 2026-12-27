use super::PALETTES;
use gpui::{Hsla, Rgba, rgb};
use std::sync::OnceLock;

const READABLE: f32 = 4.8;
const STEP: f32 = 0.01;

pub(super) fn luminance(color: Hsla) -> f32 {
    let color = Rgba::from(color);
    let linear = |channel: f32| {
        if channel <= 0.040_45 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}

pub(super) fn contrast_of(one: f32, other: f32) -> f32 {
    (one.max(other) + 0.05) / (one.min(other) + 0.05)
}

fn hardest_surface(is_dark: bool) -> f32 {
    static HARDEST: OnceLock<[f32; 2]> = OnceLock::new();
    let hardest = HARDEST.get_or_init(|| {
        [false, true].map(|is_dark| {
            let surfaces = PALETTES.iter().flat_map(|palette| {
                let shades = if is_dark { palette.dark } else { palette.light };
                [
                    shades.background,
                    shades.surface,
                    shades.control,
                    shades.popup,
                    shades.hover,
                ]
            });
            let surfaces = surfaces.map(|shade| luminance(rgb(shade).into()));
            if is_dark {
                surfaces.fold(0.0, f32::max)
            } else {
                surfaces.fold(1.0, f32::min)
            }
        })
    });
    hardest[usize::from(is_dark)]
}

pub(super) fn readable(color: u32, is_dark: bool) -> u32 {
    let surface = hardest_surface(is_dark);
    let is_readable = |color: Hsla| {
        let own = luminance(color);
        (own > surface) == is_dark && contrast_of(own, surface) >= READABLE
    };
    let mut shown = Hsla::from(rgb(color));
    if is_readable(shown) {
        return color;
    }
    let step = if is_dark { STEP } else { -STEP };
    while !is_readable(shown) && (0.0..=1.0).contains(&(shown.l + step)) {
        shown.l += step;
    }
    u32::from(Rgba::from(shown)) >> 8
}
