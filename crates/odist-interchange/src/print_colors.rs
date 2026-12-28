use odist_core::{ColorChoice, NamedColor, Rgb};

const OWN_COLOR_STRENGTH: f64 = 0.13;

pub struct PrintColors([u32; NamedColor::ALL.len()]);

pub const TEXT_COLORS: PrintColors = PrintColors([
    0x006b_6b6b,
    0x00c6_2828,
    0x00b8_500a,
    0x008a_6a00,
    0x002e_7d32,
    0x001f_5fbf,
    0x0070_30a0,
]);
pub const HIGHLIGHT_COLORS: PrintColors = PrintColors([
    0x00d9_d9d9,
    0x00ff_c9c9,
    0x00ff_d8a8,
    0x00ff_f176,
    0x00b9_f0bd,
    0x00b3_dcff,
    0x00e3_c8ff,
]);
pub const SHADING_COLORS: PrintColors = PrintColors([
    0x00e6_e6e6,
    0x00f8_d7d7,
    0x00fb_e3cf,
    0x00fb_f3c8,
    0x00d9_efd9,
    0x00d5_e5f8,
    0x00e8_daf5,
]);

impl PrintColors {
    pub fn printed(&self, choice: ColorChoice) -> Rgb {
        match choice {
            ColorChoice::Exact(color) => color,
            ColorChoice::Named(name) => rgb(self.0[name as usize]),
        }
    }

    pub fn choice_of(&self, color: Rgb) -> ColorChoice {
        let mut named = NamedColor::ALL.into_iter().map(ColorChoice::Named);
        let same = named.find(|name| self.printed(*name) == color);
        same.unwrap_or(ColorChoice::Exact(color))
    }
}

pub fn printed_background(color: ColorChoice, is_own_color: bool) -> Rgb {
    let softened = |channel: u8| {
        let distance = (255.0 - f64::from(channel)) * OWN_COLOR_STRENGTH;
        (255.0 - distance).round() as u8
    };
    match color {
        ColorChoice::Exact(color) if is_own_color => Rgb {
            red: softened(color.red),
            green: softened(color.green),
            blue: softened(color.blue),
        },
        color => SHADING_COLORS.printed(color),
    }
}

const fn rgb(value: u32) -> Rgb {
    let [_, red, green, blue] = value.to_be_bytes();
    Rgb { red, green, blue }
}

#[cfg(test)]
mod tests {
    use super::{HIGHLIGHT_COLORS, SHADING_COLORS, TEXT_COLORS};
    use odist_core::{ColorChoice, NamedColor, Rgb};
    use std::collections::HashSet;

    #[test]
    fn every_name_has_its_own_color() {
        for colors in [TEXT_COLORS, HIGHLIGHT_COLORS, SHADING_COLORS] {
            let printed = NamedColor::ALL.map(|name| colors.printed(ColorChoice::Named(name)));
            let different: HashSet<Rgb> = printed.into_iter().collect();
            assert_eq!(different.len(), printed.len());
            for name in NamedColor::ALL.map(ColorChoice::Named) {
                assert_eq!(colors.choice_of(colors.printed(name)), name);
            }
        }
        let red = TEXT_COLORS.printed(ColorChoice::Named(NamedColor::Red));
        assert_eq!(red.text(), "#c62828");
        let other = Rgb::from_text("#123456").map(ColorChoice::Exact);
        assert_eq!(
            other.map(|color| TEXT_COLORS.printed(color).text()),
            Some("#123456".into())
        );
    }
}
