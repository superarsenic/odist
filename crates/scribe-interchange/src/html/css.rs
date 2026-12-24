use super::colors::{Painted, painted};
use scribe_core::style::LineStyle;

const POINTS_PER_PIXEL: f64 = 0.75;
const MOST_POINTS: f64 = 100_000.0;
const HUNDREDTHS: f64 = 100.0;
const UNITS: [(&str, f64); 6] = [
    ("px", POINTS_PER_PIXEL),
    ("pt", 1.0),
    ("pc", 12.0),
    ("mm", 72.0 / 25.4),
    ("cm", 720.0 / 25.4),
    ("in", 72.0),
];
const LINE_WIDTHS: [(&str, f64); 3] = [("thin", 0.75), ("medium", 2.25), ("thick", 3.75)];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Declaration {
    pub name: String,
    pub value: String,
}

pub fn declarations(text: &str) -> Vec<Declaration> {
    let text = without_comments(text);
    outside_quotes(&text, ';').filter_map(declaration).collect()
}

fn declaration(text: &str) -> Option<Declaration> {
    let (name, value) = text.split_once(':')?;
    let value = value.trim();
    let value = match value.rsplit_once('!') {
        Some((value, mark)) if mark.trim().eq_ignore_ascii_case("important") => value.trim_end(),
        _ => value,
    };
    let name = name.trim().to_ascii_lowercase();
    (!name.is_empty() && !value.is_empty()).then(|| Declaration {
        name,
        value: value.to_owned(),
    })
}

pub fn without_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, comment)) = rest.split_once("/*") {
        out.push_str(before);
        out.push(' ');
        rest = comment.split_once("*/").map_or("", |(_, after)| after);
    }
    out + rest
}

pub fn outside_quotes(text: &str, separator: char) -> impl Iterator<Item = &str> {
    let mut quote = None;
    let mut depth = 0_u32;
    text.split(move |letter: char| {
        match letter {
            '"' | '\'' if quote == Some(letter) => quote = None,
            '"' | '\'' if quote.is_none() => quote = Some(letter),
            '(' if quote.is_none() => depth += 1,
            ')' if quote.is_none() => depth = depth.saturating_sub(1),
            _ => {}
        }
        letter == separator && quote.is_none() && depth == 0
    })
}

pub fn words(value: &str) -> impl Iterator<Item = &str> {
    outside_quotes(value, ' ').filter(|word| !word.is_empty())
}

pub fn number(text: &str) -> Option<f64> {
    let is_plain = |letter: u8| letter.is_ascii_digit() || matches!(letter, b'.' | b'-' | b'+');
    let is_number = !text.is_empty() && text.bytes().all(is_plain);
    let number = is_number.then(|| text.parse::<f64>().ok())??;
    (number.abs() <= MOST_POINTS).then_some(number)
}

pub fn percent(text: &str) -> Option<f64> {
    number(text.trim().strip_suffix('%')?.trim_end())
}

pub fn length(text: &str) -> Option<f64> {
    let text = text.trim().to_ascii_lowercase();
    if number(&text) == Some(0.0) {
        return Some(0.0);
    }
    let (value, points) = UNITS
        .iter()
        .find_map(|(unit, points)| Some((text.strip_suffix(unit)?, points)))?;
    let points = number(value.trim_end())? * points;
    Some((points * HUNDREDTHS).round() / HUNDREDTHS)
}

pub fn pixels(text: &str) -> Option<f64> {
    Some(leading_number(text)? * POINTS_PER_PIXEL)
}

pub fn leading_number(text: &str) -> Option<f64> {
    let text = text.trim();
    let is_other = |letter: char| !letter.is_ascii_digit() && letter != '.';
    number(text.split(is_other).next()?)
}

pub fn line_width(text: &str) -> Option<f64> {
    let named = LINE_WIDTHS
        .iter()
        .find(|(name, _)| text.eq_ignore_ascii_case(name));
    named.map(|(_, width)| *width).or_else(|| length(text))
}

pub fn line_style(text: &str) -> Option<LineStyle> {
    Some(match text.to_ascii_lowercase().as_str() {
        "none" | "hidden" => LineStyle::None,
        "solid" | "groove" | "ridge" | "inset" | "outset" => LineStyle::Solid,
        "dashed" | "dot-dash" | "dot-dot-dash" => LineStyle::Dashed,
        "dotted" => LineStyle::Dotted,
        "double" => LineStyle::Double,
        _ => return None,
    })
}

pub fn first_color(value: &str) -> Option<Painted> {
    painted(value).or_else(|| words(value).find_map(painted))
}

pub fn four_sides<T: Copy>(values: &[T]) -> Option<[T; 4]> {
    Some(match *values {
        [all] => [all; 4],
        [vertical, horizontal] => [vertical, horizontal, vertical, horizontal],
        [top, horizontal, bottom] => [top, horizontal, bottom, horizontal],
        [top, right, bottom, left] => [top, right, bottom, left],
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::{Declaration, declarations, length, line_width, percent, pixels, words};

    fn pairs(text: &str) -> Vec<(String, String)> {
        let pair = |Declaration { name, value }| (name, value);
        declarations(text).into_iter().map(pair).collect()
    }

    #[test]
    fn declarations_are_split_outside_quotes_and_brackets() {
        let read = pairs(
            "Color: red ; font-family:\"a;b\", 'c:d'; background:url(data:x;y) blue !important;\
             broken; :x; empty:; /* a:b; */ margin:0",
        );
        let expected = [
            ("color", "red"),
            ("font-family", "\"a;b\", 'c:d'"),
            ("background", "url(data:x;y) blue"),
            ("margin", "0"),
        ];
        let expected = expected.map(|(name, value)| (name.to_owned(), value.to_owned()));
        assert_eq!(read, expected);
        assert_eq!(pairs("color:red /* never closed"), pairs("color:red"));
        let split: Vec<&str> = words("1px  rgb(1, 2) x").collect();
        assert_eq!(split, ["1px", "rgb(1, 2)", "x"]);
    }

    #[test]
    fn lengths_are_read_as_points() {
        for (text, points) in [
            ("16px", Some(12.0)),
            ("1.27cm", Some(36.0)),
            ("-18.0PT", Some(-18.0)),
            ("1in", Some(72.0)),
            ("0", Some(0.0)),
            ("5", None),
            ("1em", None),
            ("auto", None),
            ("infpt", None),
            ("999999999pt", None),
        ] {
            assert_eq!(length(text), points, "{text}");
        }
        assert_eq!(percent("107%"), Some(107.0));
        assert_eq!(pixels("128*"), Some(96.0));
        assert_eq!(pixels("x"), None);
        assert_eq!(line_width("Thin"), Some(0.75));
    }
}
