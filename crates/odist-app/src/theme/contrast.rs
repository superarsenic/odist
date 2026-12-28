use super::{PALETTES, Shades};
use gpui::{Hsla, Rgba, rgb};
use std::sync::OnceLock;

const READABLE: f32 = 4.8;
const LEAST_READABLE: f32 = 4.55;
const EASILY_READABLE: f32 = 7.2;
const VISIBLE: f32 = 3.1;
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

fn hardest_of(shades: &Shades, is_dark: bool) -> f32 {
    let surfaces = [
        shades.background,
        shades.surface,
        shades.control,
        shades.popup,
        shades.hover,
    ];
    let surfaces = surfaces.map(|shade| luminance(rgb(shade).into()));
    harder(surfaces.into_iter(), is_dark)
}

fn harder(surfaces: impl Iterator<Item = f32>, is_dark: bool) -> f32 {
    if is_dark {
        surfaces.fold(0.0, f32::max)
    } else {
        surfaces.fold(1.0, f32::min)
    }
}

fn hardest_surface(is_dark: bool) -> f32 {
    static HARDEST: OnceLock<[f32; 2]> = OnceLock::new();
    let hardest = HARDEST.get_or_init(|| {
        [false, true].map(|is_dark| {
            let surfaces = PALETTES.iter().map(|palette| {
                let shades = if is_dark {
                    &palette.dark
                } else {
                    &palette.light
                };
                hardest_of(shades, is_dark)
            });
            harder(surfaces, is_dark)
        })
    });
    hardest[usize::from(is_dark)]
}

pub(super) fn readable(color: u32, is_dark: bool) -> u32 {
    shifted(color, is_dark, hardest_surface(is_dark), READABLE)
}

pub(super) fn easily_readable(color: u32, is_dark: bool, shades: &Shades) -> u32 {
    shifted(color, is_dark, hardest_of(shades, is_dark), EASILY_READABLE)
}

pub(super) fn readable_in(color: u32, is_dark: bool, shades: &Shades) -> u32 {
    shifted(color, is_dark, hardest_of(shades, is_dark), LEAST_READABLE)
}

pub fn visible_on(color: u32, surface: Hsla) -> Hsla {
    let surface = luminance(surface);
    let is_dark = contrast_of(surface, 1.0) > contrast_of(surface, 0.0);
    rgb(shifted(color, is_dark, surface, VISIBLE)).into()
}

fn shifted(color: u32, is_dark: bool, surface: f32, wanted: f32) -> u32 {
    let is_readable = |color: Hsla| {
        let own = luminance(color);
        (own > surface) == is_dark && contrast_of(own, surface) >= wanted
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
