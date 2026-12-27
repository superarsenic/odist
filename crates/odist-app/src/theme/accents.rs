use super::contrast::readable;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Accent {
    pub id: &'static str,
    pub label: &'static str,
    pub(super) on_light: u32,
    pub(super) on_dark: u32,
}

const fn accent(id: &'static str, label: &'static str, on_light: u32, on_dark: u32) -> Accent {
    Accent {
        id,
        label,
        on_light,
        on_dark,
    }
}

pub const ACCENT_OF_SCHEME: &str = "scheme";
pub const OWN_ACCENT: &str = "own";

impl Accent {
    pub fn own(color: u32) -> Self {
        Self {
            id: OWN_ACCENT,
            label: "Your own colour",
            on_light: readable(color, false),
            on_dark: readable(color, true),
        }
    }
}

pub const ACCENTS: [Accent; 8] = [
    accent("blue", "Blue", 0x0005_57d1, 0x009c_c2fc),
    accent("teal", "Teal", 0x0006_6b65, 0x000b_d5c9),
    accent("green", "Green", 0x000f_6b1e, 0x001f_db3d),
    accent("yellow", "Yellow", 0x0072_5a03, 0x00ea_b806),
    accent("orange", "Orange", 0x009a_4304, 0x00fb_ad74),
    accent("red", "Red", 0x00bd_0f0f, 0x00f8_aaaa),
    accent("pink", "Pink", 0x00b3_146a, 0x00f5_a8d2),
    accent("purple", "Purple", 0x0082_1ee6, 0x00d4_b1f6),
];
