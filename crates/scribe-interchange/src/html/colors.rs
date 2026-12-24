use scribe_core::Rgb;

const NAMED: [(&str, &str); 148] = [
    ("aliceblue", "#f0f8ff"),
    ("antiquewhite", "#faebd7"),
    ("aqua", "#00ffff"),
    ("aquamarine", "#7fffd4"),
    ("azure", "#f0ffff"),
    ("beige", "#f5f5dc"),
    ("bisque", "#ffe4c4"),
    ("black", "#000000"),
    ("blanchedalmond", "#ffebcd"),
    ("blue", "#0000ff"),
    ("blueviolet", "#8a2be2"),
    ("brown", "#a52a2a"),
    ("burlywood", "#deb887"),
    ("cadetblue", "#5f9ea0"),
    ("chartreuse", "#7fff00"),
    ("chocolate", "#d2691e"),
    ("coral", "#ff7f50"),
    ("cornflowerblue", "#6495ed"),
    ("cornsilk", "#fff8dc"),
    ("crimson", "#dc143c"),
    ("cyan", "#00ffff"),
    ("darkblue", "#00008b"),
    ("darkcyan", "#008b8b"),
    ("darkgoldenrod", "#b8860b"),
    ("darkgray", "#a9a9a9"),
    ("darkgreen", "#006400"),
    ("darkgrey", "#a9a9a9"),
    ("darkkhaki", "#bdb76b"),
    ("darkmagenta", "#8b008b"),
    ("darkolivegreen", "#556b2f"),
    ("darkorange", "#ff8c00"),
    ("darkorchid", "#9932cc"),
    ("darkred", "#8b0000"),
    ("darksalmon", "#e9967a"),
    ("darkseagreen", "#8fbc8f"),
    ("darkslateblue", "#483d8b"),
    ("darkslategray", "#2f4f4f"),
    ("darkslategrey", "#2f4f4f"),
    ("darkturquoise", "#00ced1"),
    ("darkviolet", "#9400d3"),
    ("deeppink", "#ff1493"),
    ("deepskyblue", "#00bfff"),
    ("dimgray", "#696969"),
    ("dimgrey", "#696969"),
    ("dodgerblue", "#1e90ff"),
    ("firebrick", "#b22222"),
    ("floralwhite", "#fffaf0"),
    ("forestgreen", "#228b22"),
    ("fuchsia", "#ff00ff"),
    ("gainsboro", "#dcdcdc"),
    ("ghostwhite", "#f8f8ff"),
    ("gold", "#ffd700"),
    ("goldenrod", "#daa520"),
    ("gray", "#808080"),
    ("green", "#008000"),
    ("greenyellow", "#adff2f"),
    ("grey", "#808080"),
    ("honeydew", "#f0fff0"),
    ("hotpink", "#ff69b4"),
    ("indianred", "#cd5c5c"),
    ("indigo", "#4b0082"),
    ("ivory", "#fffff0"),
    ("khaki", "#f0e68c"),
    ("lavender", "#e6e6fa"),
    ("lavenderblush", "#fff0f5"),
    ("lawngreen", "#7cfc00"),
    ("lemonchiffon", "#fffacd"),
    ("lightblue", "#add8e6"),
    ("lightcoral", "#f08080"),
    ("lightcyan", "#e0ffff"),
    ("lightgoldenrodyellow", "#fafad2"),
    ("lightgray", "#d3d3d3"),
    ("lightgreen", "#90ee90"),
    ("lightgrey", "#d3d3d3"),
    ("lightpink", "#ffb6c1"),
    ("lightsalmon", "#ffa07a"),
    ("lightseagreen", "#20b2aa"),
    ("lightskyblue", "#87cefa"),
    ("lightslategray", "#778899"),
    ("lightslategrey", "#778899"),
    ("lightsteelblue", "#b0c4de"),
    ("lightyellow", "#ffffe0"),
    ("lime", "#00ff00"),
    ("limegreen", "#32cd32"),
    ("linen", "#faf0e6"),
    ("magenta", "#ff00ff"),
    ("maroon", "#800000"),
    ("mediumaquamarine", "#66cdaa"),
    ("mediumblue", "#0000cd"),
    ("mediumorchid", "#ba55d3"),
    ("mediumpurple", "#9370db"),
    ("mediumseagreen", "#3cb371"),
    ("mediumslateblue", "#7b68ee"),
    ("mediumspringgreen", "#00fa9a"),
    ("mediumturquoise", "#48d1cc"),
    ("mediumvioletred", "#c71585"),
    ("midnightblue", "#191970"),
    ("mintcream", "#f5fffa"),
    ("mistyrose", "#ffe4e1"),
    ("moccasin", "#ffe4b5"),
    ("navajowhite", "#ffdead"),
    ("navy", "#000080"),
    ("oldlace", "#fdf5e6"),
    ("olive", "#808000"),
    ("olivedrab", "#6b8e23"),
    ("orange", "#ffa500"),
    ("orangered", "#ff4500"),
    ("orchid", "#da70d6"),
    ("palegoldenrod", "#eee8aa"),
    ("palegreen", "#98fb98"),
    ("paleturquoise", "#afeeee"),
    ("palevioletred", "#db7093"),
    ("papayawhip", "#ffefd5"),
    ("peachpuff", "#ffdab9"),
    ("peru", "#cd853f"),
    ("pink", "#ffc0cb"),
    ("plum", "#dda0dd"),
    ("powderblue", "#b0e0e6"),
    ("purple", "#800080"),
    ("rebeccapurple", "#663399"),
    ("red", "#ff0000"),
    ("rosybrown", "#bc8f8f"),
    ("royalblue", "#4169e1"),
    ("saddlebrown", "#8b4513"),
    ("salmon", "#fa8072"),
    ("sandybrown", "#f4a460"),
    ("seagreen", "#2e8b57"),
    ("seashell", "#fff5ee"),
    ("sienna", "#a0522d"),
    ("silver", "#c0c0c0"),
    ("skyblue", "#87ceeb"),
    ("slateblue", "#6a5acd"),
    ("slategray", "#708090"),
    ("slategrey", "#708090"),
    ("snow", "#fffafa"),
    ("springgreen", "#00ff7f"),
    ("steelblue", "#4682b4"),
    ("tan", "#d2b48c"),
    ("teal", "#008080"),
    ("thistle", "#d8bfd8"),
    ("tomato", "#ff6347"),
    ("turquoise", "#40e0d0"),
    ("violet", "#ee82ee"),
    ("wheat", "#f5deb3"),
    ("white", "#ffffff"),
    ("whitesmoke", "#f5f5f5"),
    ("yellow", "#ffff00"),
    ("yellowgreen", "#9acd32"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Painted {
    Nothing,
    Automatic,
    With(Rgb),
}

impl Painted {
    pub fn color(self) -> Option<Rgb> {
        match self {
            Self::With(color) => Some(color),
            Self::Nothing | Self::Automatic => None,
        }
    }
}

pub fn painted(text: &str) -> Option<Painted> {
    let text = text.trim().to_ascii_lowercase();
    match text.as_str() {
        "transparent" | "none" => return Some(Painted::Nothing),
        "auto" | "currentcolor" | "windowtext" | "window" => return Some(Painted::Automatic),
        _ => {}
    }
    if let Some(digits) = text.strip_prefix('#') {
        return by_digits(digits);
    }
    if let Some(channels) = text.strip_prefix("rgb") {
        return by_channels(channels.strip_prefix('a').unwrap_or(channels));
    }
    let at = NAMED.binary_search_by_key(&text.as_str(), |(name, _)| name);
    let (_, digits) = NAMED.get(at.ok()?)?;
    Rgb::from_text(digits).map(Painted::With)
}

fn by_digits(digits: &str) -> Option<Painted> {
    if !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    let (color, opacity) = match digits.len() {
        3 | 4 => (doubled(digits.get(..3)?), digits.get(3..)?),
        6 | 8 => (digits.get(..6)?.to_owned(), digits.get(6..)?),
        _ => return None,
    };
    if !opacity.is_empty() && opacity.bytes().all(|digit| digit == b'0') {
        return Some(Painted::Nothing);
    }
    Rgb::from_text(&format!("#{color}")).map(Painted::With)
}

fn doubled(digits: &str) -> String {
    digits.chars().flat_map(|digit| [digit, digit]).collect()
}

fn by_channels(text: &str) -> Option<Painted> {
    let inside = text.trim().strip_prefix('(')?.strip_suffix(')')?;
    let separators = [',', '/', ' '];
    let mut parts = inside.split(separators).filter(|part| !part.is_empty());
    let [red, green, blue] = [parts.next()?, parts.next()?, parts.next()?].map(channel);
    let opacity = parts
        .next()
        .and_then(|part| part.trim_end_matches('%').parse::<f64>().ok());
    if opacity.is_some_and(|opacity| opacity <= 0.0) {
        return Some(Painted::Nothing);
    }
    Some(Painted::With(Rgb {
        red: red?,
        green: green?,
        blue: blue?,
    }))
}

fn channel(text: &str) -> Option<u8> {
    let value = match text.strip_suffix('%') {
        Some(percent) => percent.parse::<f64>().ok()? * 2.55,
        None => text.parse::<f64>().ok()?,
    };
    value
        .is_finite()
        .then(|| value.round().clamp(0.0, 255.0) as u8)
}

#[cfg(test)]
mod tests {
    use super::{NAMED, Painted, painted};

    fn text_of(color: &str) -> Option<String> {
        painted(color)?.color().map(|color| color.text())
    }

    #[test]
    fn colors_are_read_in_every_form() {
        assert!(NAMED.is_sorted());
        for (written, read) in [
            ("#F00", "#ff0000"),
            ("#12345678", "#123456"),
            ("rgb(255, 0, 16)", "#ff0010"),
            ("rgba(255,0,16,0.5)", "#ff0010"),
            ("rgb(100% 0% 0% / 50%)", "#ff0000"),
            (" Navy ", "#000080"),
        ] {
            assert_eq!(text_of(written).as_deref(), Some(read), "{written}");
        }
        for nothing in ["transparent", "rgba(0, 0, 0, 0)", "#00000000", "#abc0"] {
            assert_eq!(painted(nothing), Some(Painted::Nothing), "{nothing}");
        }
        assert_eq!(painted("windowtext"), Some(Painted::Automatic));
        for unreadable in [
            "",
            "#é1234",
            "#12",
            "rgb(1,2)",
            "rgb(a,b,c)",
            "url(x)",
            "inherit",
        ] {
            assert_eq!(painted(unreadable), None, "{unreadable}");
        }
    }
}
