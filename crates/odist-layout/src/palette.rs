use crate::boxes::Framing;
use crate::written::PaintChoice;
use odist_core::{ColorChoice, NamedColor, Rgb};
use odist_scene::Color;
use odist_text::Paint;

const READABLE_CONTRAST: f32 = 4.5;
const DARK_PAGE_LUMINANCE: f32 = 0.2;
const HIGHLIGHT_ON_DARK_PAGES: f32 = 0.32;
const BOX_FILL_STRENGTH: f32 = 0.13;
const CELL_SHADING_STRENGTH: f32 = 0.25;
const LINE_STRENGTH: f32 = 0.5;
const LIGHTENING_STEPS: u8 = 20;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub page: Color,
    pub text: Color,
    pub caret: Color,
    pub selection: Color,
    pub matches: Color,
    pub unknown_words: Color,
    pub line_numbers: Color,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Backdrop {
    pub(crate) color: Color,
    pub(crate) text: Color,
}

impl Backdrop {
    pub(crate) fn plain(&self) -> Paint {
        Paint {
            text: self.text,
            highlight: None,
        }
    }

    pub(crate) fn line(&self) -> Color {
        blended(self.color, self.text, LINE_STRENGTH)
    }
}

impl Palette {
    pub(crate) fn backdrop(&self, framing: Option<&Framing>, own: Option<ColorChoice>) -> Backdrop {
        let fill = framing.and_then(|framing| self.box_fill(framing));
        let color = fill.unwrap_or(self.page);
        let is_exact = framing.is_some_and(|framing| {
            let background = framing.style.look.background;
            matches!(background, Some(ColorChoice::Exact(_))) && !framing.has_own_color
        });
        let usual = if is_exact {
            readable_on(color, self.text, self.page)
        } else {
            self.text
        };
        Backdrop {
            color,
            text: own.map_or(usual, |own| ink(own, color)),
        }
    }

    pub(crate) fn cell_backdrop(&self, shading: ColorChoice, own: Option<ColorChoice>) -> Backdrop {
        let color = self.shading(shading);
        let usual = match shading {
            ColorChoice::Exact(_) => readable_on(color, self.text, self.page),
            ColorChoice::Named(_) => self.text,
        };
        Backdrop {
            color,
            text: own.map_or(usual, |own| ink(own, color)),
        }
    }

    pub fn text_on(&self, shading: Option<ColorChoice>) -> Color {
        shading.map_or(self.text, |shading| self.cell_backdrop(shading, None).text)
    }

    pub fn shading(&self, choice: ColorChoice) -> Color {
        match choice {
            ColorChoice::Exact(exact) => color_of(exact),
            ColorChoice::Named(_) => blended(self.page, hue(choice), CELL_SHADING_STRENGTH),
        }
    }

    pub(crate) fn border(&self, own: Option<Rgb>) -> Color {
        own.map_or(self.line_numbers, color_of)
    }

    pub(crate) fn box_fill(&self, framing: &Framing) -> Option<Color> {
        match framing.style.look.background? {
            ColorChoice::Exact(_) if framing.has_own_color => {
                let own = framing.style.look.background?;
                Some(blended(self.page, hue(own), BOX_FILL_STRENGTH))
            }
            choice => Some(self.box_background(choice)),
        }
    }

    pub fn box_background(&self, choice: ColorChoice) -> Color {
        match choice {
            ColorChoice::Exact(exact) => color_of(exact),
            ColorChoice::Named(_) => blended(self.page, hue(choice), BOX_FILL_STRENGTH),
        }
    }

    pub fn box_edge(&self, choice: Option<ColorChoice>) -> Color {
        choice.map_or(self.text, hue)
    }

    pub(crate) fn box_line(&self, framing: &Framing) -> Color {
        self.box_edge(framing.style.look.edge_color)
    }

    pub(crate) fn paint(&self, choice: &PaintChoice, backdrop: &Backdrop) -> Paint {
        let highlight = choice.highlight.map(|choice| self.highlight(choice));
        let background = highlight.unwrap_or(backdrop.color);
        let link = choice.link.then_some(ColorChoice::Named(NamedColor::Blue));
        let plain = match highlight {
            Some(highlight) => readable_on(highlight, self.text, self.page),
            None => backdrop.text,
        };
        Paint {
            text: choice
                .color
                .or(link)
                .map_or(plain, |choice| ink(choice, background)),
            highlight,
        }
    }

    pub fn text_color(&self, choice: ColorChoice) -> Color {
        ink(choice, self.page)
    }

    pub fn highlight(&self, choice: ColorChoice) -> Color {
        let name = match choice {
            ColorChoice::Exact(exact) => return color_of(exact),
            ColorChoice::Named(name) => name,
        };
        let printed = printed_highlight(name);
        if luminance(self.page) < DARK_PAGE_LUMINANCE {
            blended(self.page, printed, HIGHLIGHT_ON_DARK_PAGES)
        } else {
            printed
        }
    }
}

fn hue(choice: ColorChoice) -> Color {
    let name = match choice {
        ColorChoice::Exact(exact) => return color_of(exact),
        ColorChoice::Named(name) => name,
    };
    from_code(match name {
        NamedColor::Grey => 0x888888,
        NamedColor::Red => 0xE03E3E,
        NamedColor::Orange => 0xE8863A,
        NamedColor::Yellow => 0xE0C030,
        NamedColor::Green => 0x3FA650,
        NamedColor::Blue => 0x3B82E0,
        NamedColor::Purple => 0x9A5FD0,
    })
}

fn ink(choice: ColorChoice, background: Color) -> Color {
    let color = match choice {
        ColorChoice::Named(name) => {
            let (printed, on_dark) = text_colors(name);
            readable_on(background, printed, on_dark)
        }
        ColorChoice::Exact(exact) => color_of(exact),
    };
    if luminance(background) < DARK_PAGE_LUMINANCE {
        lightened_until_readable(color, background)
    } else {
        color
    }
}

fn text_colors(name: NamedColor) -> (Color, Color) {
    let (printed, on_dark) = match name {
        NamedColor::Grey => (0x6B6B6B, 0xA9ADB6),
        NamedColor::Red => (0xC62828, 0xFF8A80),
        NamedColor::Orange => (0xB8500A, 0xFFB074),
        NamedColor::Yellow => (0x8A6A00, 0xF2D060),
        NamedColor::Green => (0x2E7D32, 0x81D68A),
        NamedColor::Blue => (0x1F5FBF, 0x8AB4FF),
        NamedColor::Purple => (0x7030A0, 0xD0A0FF),
    };
    (from_code(printed), from_code(on_dark))
}

fn printed_highlight(name: NamedColor) -> Color {
    from_code(match name {
        NamedColor::Grey => 0xD9D9D9,
        NamedColor::Red => 0xFFC9C9,
        NamedColor::Orange => 0xFFD8A8,
        NamedColor::Yellow => 0xFFF176,
        NamedColor::Green => 0xB9F0BD,
        NamedColor::Blue => 0xB3DCFF,
        NamedColor::Purple => 0xE3C8FF,
    })
}

fn from_code(code: u32) -> Color {
    let [_, red, green, blue] = code.to_be_bytes();
    Color::rgb(red, green, blue)
}

fn color_of(exact: Rgb) -> Color {
    Color::rgb(exact.red, exact.green, exact.blue)
}

fn luminance(color: Color) -> f32 {
    const GAMMA: f32 = 2.2;
    0.2126 * color.red.powf(GAMMA)
        + 0.7152 * color.green.powf(GAMMA)
        + 0.0722 * color.blue.powf(GAMMA)
}

fn contrast(one: Color, other: Color) -> f32 {
    const FLARE: f32 = 0.05;
    let (one, other) = (luminance(one), luminance(other));
    (one.max(other) + FLARE) / (one.min(other) + FLARE)
}

fn readable_on(background: Color, usual: Color, other: Color) -> Color {
    if contrast(background, usual) >= contrast(background, other) {
        usual
    } else {
        other
    }
}

fn blended(from: Color, to: Color, share: f32) -> Color {
    let mixed = |from: f32, to: f32| from + (to - from) * share;
    Color {
        red: mixed(from.red, to.red),
        green: mixed(from.green, to.green),
        blue: mixed(from.blue, to.blue),
        alpha: 1.0,
    }
}

fn lightened_until_readable(color: Color, background: Color) -> Color {
    (0..=LIGHTENING_STEPS)
        .map(|step| {
            let share = f32::from(step) / f32::from(LIGHTENING_STEPS);
            blended(color, Color::WHITE, share)
        })
        .find(|&lighter| contrast(lighter, background) >= READABLE_CONTRAST)
        .unwrap_or(Color::WHITE)
}

#[cfg(test)]
mod tests {
    use super::{Palette, READABLE_CONTRAST, contrast};
    use crate::written::PaintChoice;
    use odist_core::{ColorChoice, NamedColor, Rgb};
    use odist_scene::Color;

    fn palette(page: Color, text: Color) -> Palette {
        Palette {
            page,
            text,
            caret: text,
            selection: text,
            matches: text,
            unknown_words: text,
            line_numbers: text,
        }
    }

    #[test]
    fn coloured_text_stays_readable_on_light_and_dark_pages() {
        let light = palette(Color::WHITE, Color::BLACK);
        let dark = palette(Color::rgb(20, 20, 24), Color::rgb(220, 220, 220));
        let navy = Rgb {
            red: 0,
            green: 0,
            blue: 90,
        };
        for color in [
            ColorChoice::Named(NamedColor::Red),
            ColorChoice::Named(NamedColor::Yellow),
            ColorChoice::Exact(navy),
        ] {
            let choice = PaintChoice {
                color: Some(color),
                ..PaintChoice::default()
            };
            for palette in [light, dark] {
                let shown = palette.paint(&choice, &palette.backdrop(None, None)).text;
                assert!(contrast(shown, palette.page) >= READABLE_CONTRAST);
            }
        }
    }

    #[test]
    fn plain_text_on_a_bright_highlight_is_dark_on_every_page() {
        let highlighted = PaintChoice {
            highlight: Some(ColorChoice::Exact(Rgb {
                red: 255,
                green: 255,
                blue: 0,
            })),
            ..PaintChoice::default()
        };
        let dark = palette(Color::BLACK, Color::WHITE);
        assert_eq!(
            dark.paint(&highlighted, &dark.backdrop(None, None)).text,
            Color::BLACK
        );
        let link = PaintChoice {
            link: true,
            ..PaintChoice::default()
        };
        assert_ne!(
            dark.paint(&link, &dark.backdrop(None, None)).text,
            Color::WHITE
        );
    }
}
