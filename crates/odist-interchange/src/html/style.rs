use super::colors::{Painted, painted};
use super::css::{
    Declaration, declarations, first_color, four_sides, leading_number, length, line_style,
    line_width, number, outside_quotes, percent, pixels, words,
};
use super::tree::Element;
use crate::link::external;
use crate::print_colors::{HIGHLIGHT_COLORS, PrintColors, TEXT_COLORS};
use odist_core::style::{LineSpacing, LineSpacingRule, LineStyle};
use odist_core::{
    Alignment, CellSide, CharacterStyleRef, ColorChoice, ListKind, Look, Marks, NamedColor, Rgb,
    TableAlignment,
};
use std::sync::Arc;

const GENERIC_FONTS: [&str; 11] = [
    "serif",
    "sans-serif",
    "monospace",
    "cursive",
    "fantasy",
    "system-ui",
    "inherit",
    "initial",
    "unset",
    "-apple-system",
    "blinkmacsystemfont",
];
const LONGEST_FONT_NAME: usize = 200;
const LONGEST_LANGUAGE: usize = 35;
const LIGHTEST_BOLD: f64 = 600.0;
const TEXT_SIZES: [f64; 2] = [4.0, 400.0];
const FAINTEST_HUE: u8 = 24;
const SIDES: [(&str, CellSide); 4] = [
    ("top", CellSide::Top),
    ("right", CellSide::Right),
    ("bottom", CellSide::Bottom),
    ("left", CellSide::Left),
];

#[derive(Clone, Debug, Default)]
pub struct TextStyle {
    pub look: Look,
    pub is_code: bool,
    pub keeps_spaces: bool,
    pub keeps_lines: bool,
    pub is_spacer: bool,
    pub is_rtl: bool,
    pub link: Option<Arc<str>>,
    pub alignment: Alignment,
    pub table_alignment: TableAlignment,
    pub line_spacing: Option<LineSpacing>,
    pub first_line_indent: Option<f64>,
    pub list_kind: Option<ListKind>,
    font: Option<Arc<str>>,
    size_tenths: Option<u16>,
    color: Option<Rgb>,
    highlight: Option<ColorChoice>,
    language: Option<Arc<str>>,
}

impl TextStyle {
    pub fn marks(&self, is_heading: bool) -> Marks {
        let has_own_look = self.link.is_none();
        let mut look = self.look;
        if is_heading {
            look = look.without(Look::BOLD);
        }
        if !has_own_look {
            look = look.without(Look::UNDERLINE);
        }
        let color = self.color.filter(|_| has_own_look);
        Marks {
            look,
            font: self.font.clone(),
            size_tenths: self.size_tenths,
            color: color.and_then(|color| choice_of(color, &TEXT_COLORS)),
            highlight: self.highlight,
            style: self.is_code.then_some(CharacterStyleRef::Code),
            link: self.link.clone(),
            language: self.language.clone(),
            ..Marks::default()
        }
    }

    fn set(&mut self, look: Look, is_on: bool) {
        self.look = if is_on {
            self.look.with(look)
        } else {
            self.look.without(look)
        };
    }
}

pub(crate) fn choice_of(color: Rgb, palette: &PrintColors) -> Option<ColorChoice> {
    let choice = palette.choice_of(color);
    let channels = [color.red, color.green, color.blue];
    let most = channels.into_iter().max().unwrap_or_default();
    let least = channels.into_iter().min().unwrap_or_default();
    let is_plain = most - least <= FAINTEST_HUE;
    (!is_plain || matches!(choice, ColorChoice::Named(_))).then_some(choice)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Margin {
    Automatic,
    Points(f64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Width {
    Points(f64),
    Percent(f64),
    Share(f64),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Side {
    pub style: Option<LineStyle>,
    pub width: Option<f64>,
    pub color: Option<Rgb>,
}

#[derive(Clone, Debug, Default)]
pub struct BoxStyle {
    pub is_hidden: bool,
    pub starts_page: bool,
    pub is_list_marker: bool,
    pub word_list: Option<String>,
    pub margins: [Option<Margin>; 4],
    pub padding: [Option<f64>; 4],
    pub borders: [Side; 4],
    pub background: Option<Painted>,
    pub width: Option<Width>,
    pub vertical_alignment: Option<&'static str>,
}

impl BoxStyle {
    pub fn margin(&self, side: CellSide) -> Option<f64> {
        match self.margins[side as usize]? {
            Margin::Points(points) => Some(points),
            Margin::Automatic => None,
        }
    }
}

pub struct ElementStyle {
    pub text: TextStyle,
    pub shape: BoxStyle,
}

impl ElementStyle {
    pub fn of(element: &Element, around: &TextStyle, rules: &[&Declaration]) -> Self {
        let mut style = Self {
            text: around.clone(),
            shape: BoxStyle::default(),
        };
        style.apply_tag(element);
        style.apply_attributes(element);
        for rule in rules {
            style.apply(rule);
        }
        for own in declarations(element.attribute("style").unwrap_or_default()) {
            style.apply(&own);
        }
        if let Some(Painted::With(color)) = style.shape.background.filter(|_| is_inline(element)) {
            style.text.highlight = choice_of(color, &HIGHLIGHT_COLORS);
        }
        style
    }

    fn apply_tag(&mut self, element: &Element) {
        let text = &mut self.text;
        match element.name() {
            "b" | "strong" => text.look |= Look::BOLD,
            "th" => {
                text.look |= Look::BOLD;
                text.alignment = Alignment::Center;
            }
            "i" | "em" | "cite" | "dfn" | "var" | "address" => text.look |= Look::ITALIC,
            "u" | "ins" => text.look |= Look::UNDERLINE,
            "s" | "strike" | "del" => text.look |= Look::STRIKETHROUGH,
            "sup" => text.look |= Look::SUPERSCRIPT,
            "sub" => text.look |= Look::SUBSCRIPT,
            "mark" => text.highlight = Some(ColorChoice::Named(NamedColor::Yellow)),
            "code" | "tt" | "kbd" | "samp" => text.is_code = true,
            "pre" => {
                text.is_code = true;
                text.keeps_spaces = true;
                text.keeps_lines = true;
            }
            "center" => self.place("center"),
            "a" => {
                let address = element.attribute("href").and_then(external);
                text.link = address.or_else(|| text.link.take());
            }
            "ol" => text.list_kind = Some(ListKind::Number),
            "ul" | "menu" | "dir" => text.list_kind = Some(ListKind::Bullet),
            "table" => {
                text.alignment = Alignment::Start;
                text.first_line_indent = None;
            }
            _ => {}
        }
        if element.attribute("class") == Some("Apple-converted-space") {
            self.text.is_spacer = true;
        }
    }

    fn apply_attributes(&mut self, element: &Element) {
        let language = element.attribute("lang");
        if let Some(language) = language.or_else(|| element.attribute("xml:lang")) {
            self.text.language = language_of(language);
        }
        if let Some(direction) = element.attribute("dir") {
            self.turn(direction);
        }
        if let Some(alignment) = element.attribute("align") {
            if element.name() == "table" {
                self.text.table_alignment = table_alignment_of(alignment);
            } else {
                self.place(alignment);
            }
        }
        if let Some(kind) = element.attribute("type") {
            self.shape_list(kind);
        }
        if let Some(vertical) = element.attribute("valign") {
            self.shape.vertical_alignment = vertical_alignment_of(vertical);
        }
        if let Some(color) = element.attribute("bgcolor").and_then(painted) {
            self.shape.background = Some(color);
        }
        if let Some(width) = element.attribute("width") {
            self.shape.width = width_of_attribute(width);
        }
        if element.name() == "font" {
            if let Some(color) = element.attribute("color").and_then(painted) {
                self.text.color = color.color();
            }
            if let Some(face) = element.attribute("face") {
                self.text.font = font_of(face);
            }
        }
    }

    fn apply(&mut self, declaration: &Declaration) {
        let value = declaration.value.as_str();
        let word = value.to_ascii_lowercase();
        let word = word.as_str();
        match declaration.name.as_str() {
            "font-weight" => self.set_weight(word),
            "font-style" => {
                let is_slanted = word.starts_with("italic") || word.starts_with("oblique");
                self.text.set(Look::ITALIC, is_slanted);
            }
            "text-decoration" | "text-decoration-line" => {
                let has = |line| words(word).any(|word| word == line);
                if has("none") {
                    let lines = Look::UNDERLINE | Look::STRIKETHROUGH;
                    self.text.set(lines, false);
                }
                if has("underline") {
                    self.text.set(Look::UNDERLINE, true);
                }
                if has("line-through") {
                    self.text.set(Look::STRIKETHROUGH, true);
                }
            }
            "text-transform" => self.text.set(Look::ALL_CAPS, word == "uppercase"),
            "font-variant" | "font-variant-caps" => {
                let is_small = words(word).any(|word| word == "small-caps");
                self.text.set(Look::SMALL_CAPS, is_small);
            }
            "font-family" => self.text.font = font_of(value).or_else(|| self.text.font.take()),
            "font-size" => {
                if let Some(points) = length(word).filter(|points| *points > 0.0) {
                    self.text.size_tenths = Some(tenths(points));
                }
            }
            "color" => {
                if let Some(color) = painted(word) {
                    self.text.color = color.color();
                }
            }
            "background" | "background-color" => {
                if let Some(color) = first_color(word) {
                    self.shape.background = Some(color);
                }
            }
            "vertical-align" => self.set_vertical_alignment(word),
            "white-space" => {
                self.text.keeps_lines = word.starts_with("pre") || word == "break-spaces";
                self.text.keeps_spaces = self.text.keeps_lines && word != "pre-line";
            }
            "white-space-collapse" => {
                self.text.keeps_lines = word.starts_with("preserve") || word == "break-spaces";
                self.text.keeps_spaces = self.text.keeps_lines && word != "preserve-breaks";
            }
            "text-align" => self.align(word),
            "direction" => self.turn(word),
            "line-height" => self.set_line_height(word),
            "text-indent" => self.text.first_line_indent = length(word),
            "list-style-type" | "list-style" => {
                if let Some(kind) = words(value).next() {
                    self.shape_list(kind);
                }
            }
            "display" => self.shape.is_hidden = word == "none",
            "mso-hide" => self.shape.is_hidden = word == "all",
            "mso-element" => self.shape.is_hidden = word == "comment-list",
            "mso-spacerun" => self.text.is_spacer = word == "yes",
            "mso-list" if word == "ignore" => self.shape.is_list_marker = true,
            "mso-list" if word.contains("level") => self.shape.word_list = Some(word.to_owned()),
            "page-break-before" | "break-before" => {
                self.shape.starts_page = matches!(word, "always" | "page");
            }
            "width" => {
                let percent = percent(word).map(Width::Percent);
                let width = percent.or_else(|| length(word).map(Width::Points));
                self.shape.width = width.or(self.shape.width);
            }
            name => self.apply_to_sides(name, word),
        }
    }

    fn apply_to_sides(&mut self, name: &str, value: &str) {
        let shape = &mut self.shape;
        if let Some(rest) = name.strip_prefix("border") {
            return shape.apply_border(rest, value);
        }
        let (property, side) = name.split_once('-').unwrap_or((name, ""));
        let margin = |word: &str| match word {
            "auto" => Some(Margin::Automatic),
            _ => length(word).map(Margin::Points),
        };
        let side = match (side, self.text.is_rtl) {
            ("inline-start", false) | ("inline-end", true) => "left",
            ("inline-start", true) | ("inline-end", false) => "right",
            _ => side,
        };
        match property {
            "margin" => set_sides(&mut shape.margins, side, value, margin),
            "padding" => set_sides(&mut shape.padding, side, value, length),
            _ => {}
        }
    }

    fn set_weight(&mut self, word: &str) {
        let is_bold = match word {
            "bold" | "bolder" => true,
            "normal" | "lighter" => false,
            _ => match number(word) {
                Some(weight) => weight >= LIGHTEST_BOLD,
                None => return,
            },
        };
        self.text.set(Look::BOLD, is_bold);
    }

    fn set_vertical_alignment(&mut self, word: &str) {
        match word {
            "super" => self.text.set(Look::SUPERSCRIPT, true),
            "sub" => self.text.set(Look::SUBSCRIPT, true),
            "baseline" => self.text.look = without_position(self.text.look),
            _ => {
                let vertical = vertical_alignment_of(word);
                self.shape.vertical_alignment = vertical.or(self.shape.vertical_alignment);
            }
        }
    }

    fn set_line_height(&mut self, word: &str) {
        let proportion = percent(word).map(|percent| percent / 100.0);
        let proportion = number(word).or(proportion);
        let spacing = |rule, value| LineSpacing { rule, value };
        let proportional = proportion.map(|value| spacing(LineSpacingRule::Proportional, value));
        let exact = length(word).map(|points| spacing(LineSpacingRule::Exactly, points));
        let found = proportional.or(exact);
        self.text.line_spacing = found.filter(|spacing| spacing.value > 0.0);
    }

    fn shape_list(&mut self, kind: &str) {
        let kind = match kind {
            "a" | "A" | "i" | "I" | "1" => ListKind::Number,
            _ => match kind.to_ascii_lowercase().as_str() {
                "disc" | "circle" | "square" => ListKind::Bullet,
                kind if is_counting(kind) => ListKind::Number,
                _ => return,
            },
        };
        self.text.list_kind = Some(kind);
    }

    fn turn(&mut self, direction: &str) {
        match direction.to_ascii_lowercase().as_str() {
            "rtl" => self.text.is_rtl = true,
            "ltr" => self.text.is_rtl = false,
            _ => {}
        }
    }

    fn place(&mut self, alignment: &str) {
        self.align(&alignment.to_ascii_lowercase());
        self.text.table_alignment = table_alignment_of(alignment);
    }

    fn align(&mut self, word: &str) {
        self.text.alignment = match (word.trim_start_matches("-webkit-"), self.text.is_rtl) {
            ("center" | "middle", _) => Alignment::Center,
            ("justify", _) => Alignment::Justify,
            ("start", _) | ("left", false) | ("right", true) => Alignment::Start,
            ("end", _) | ("right", false) | ("left", true) => Alignment::End,
            _ => return,
        };
    }
}

impl BoxStyle {
    fn apply_border(&mut self, name: &str, value: &str) {
        let name = name.strip_prefix('-').unwrap_or(name);
        let (side, part) = name.split_once('-').unwrap_or((name, ""));
        let at = SIDES.iter().position(|(name, _)| *name == side);
        let (sides, part) = match at {
            Some(at) => (at..at + 1, part),
            None => (0..SIDES.len(), name),
        };
        let words: Vec<&str> = words(value).collect();
        if part.is_empty() {
            let line = whole_line(&words);
            return self.borders[sides].fill(line);
        }
        let values = four_sides(&words);
        let Some(values) = values.filter(|_| matches!(part, "style" | "width" | "color")) else {
            return;
        };
        for index in sides {
            let border = &mut self.borders[index];
            let value = values[index];
            match part {
                "style" => border.style = line_style(value),
                "width" => border.width = line_width(value),
                _ => border.color = painted(value).and_then(Painted::color),
            }
        }
    }
}

fn whole_line(words: &[&str]) -> Side {
    let find_color = || words.iter().find_map(|word| painted(word)?.color());
    let style = words.iter().find_map(|word| line_style(word));
    Side {
        style: Some(style.unwrap_or(LineStyle::None)),
        width: words.iter().find_map(|word| line_width(word)),
        color: find_color(),
    }
}

fn set_sides<T: Copy>(
    sides: &mut [Option<T>; 4],
    name: &str,
    value: &str,
    read: impl Fn(&str) -> Option<T>,
) {
    if name.is_empty() {
        let values: Vec<Option<T>> = words(value).map(read).collect();
        *sides = four_sides(&values).unwrap_or(*sides);
    } else if let Some(at) = SIDES.iter().position(|(side, _)| *side == name) {
        sides[at] = read(value).or(sides[at]);
    }
}

fn is_inline(element: &Element) -> bool {
    matches!(
        element.name(),
        "span" | "font" | "mark" | "a" | "b" | "strong" | "i" | "em" | "u" | "s" | "ins" | "del"
    )
}

fn is_counting(kind: &str) -> bool {
    kind.starts_with("decimal")
        || ["-alpha", "-latin", "-roman", "-greek"]
            .iter()
            .any(|end| kind.ends_with(end))
}

fn without_position(look: Look) -> Look {
    look.without(Look::SUPERSCRIPT).without(Look::SUBSCRIPT)
}

fn tenths(points: f64) -> u16 {
    let [smallest, largest] = TEXT_SIZES;
    (points.clamp(smallest, largest) * 10.0).round() as u16
}

fn vertical_alignment_of(text: &str) -> Option<&'static str> {
    let names = ["top", "middle", "bottom"];
    names
        .into_iter()
        .find(|name| text.eq_ignore_ascii_case(name))
}

fn table_alignment_of(text: &str) -> TableAlignment {
    match text.to_ascii_lowercase().as_str() {
        "center" | "middle" => TableAlignment::Center,
        "right" => TableAlignment::End,
        _ => TableAlignment::Start,
    }
}

fn width_of_attribute(text: &str) -> Option<Width> {
    let text = text.trim();
    let is_share = text.ends_with('*');
    let share = || leading_number(text).filter(|_| is_share).map(Width::Share);
    let points = || pixels(text).map(Width::Points);
    let percent = percent(text).map(Width::Percent);
    percent.or_else(share).or_else(points)
}

fn font_of(families: &str) -> Option<Arc<str>> {
    outside_quotes(families, ',').find_map(|family| {
        let name = family.trim().trim_matches(['"', '\'']).trim();
        let is_generic = GENERIC_FONTS
            .iter()
            .any(|generic| name.eq_ignore_ascii_case(generic));
        let is_unusable = |letter: char| letter.is_control() || matches!(letter, '(' | ')');
        let is_name = !name.is_empty() && name.len() <= LONGEST_FONT_NAME;
        (is_name && !is_generic && !name.contains(is_unusable)).then(|| name.into())
    })
}

pub(crate) fn language_of(text: &str) -> Option<Arc<str>> {
    let text = text.trim();
    let is_part = |part: &str| {
        (1..=8).contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_alphanumeric())
    };
    let is_language = text.len() <= LONGEST_LANGUAGE && text.split('-').all(is_part);
    if !is_language || text.eq_ignore_ascii_case("x-none") {
        return None;
    }
    let mut parts = text.split('-').map(str::to_ascii_lowercase);
    let mut out = parts.next()?;
    for part in parts {
        out.push('-');
        match part.len() {
            2 => out += &part.to_ascii_uppercase(),
            4 if !part.starts_with(|digit: char| digit.is_ascii_digit()) => {
                let (first, rest) = part.split_at(1);
                out += &first.to_ascii_uppercase();
                out += rest;
            }
            _ => out += &part,
        }
    }
    Some(out.into())
}

#[cfg(test)]
mod tests {
    use super::{Width, font_of, language_of, width_of_attribute};

    #[test]
    fn the_first_real_font_is_taken() {
        let long = "x".repeat(201);
        for (families, font) in [
            ("\"Comic Neue\", sans-serif", Some("Comic Neue")),
            ("-apple-system, BlinkMacSystemFont, 'A, B'", Some("A, B")),
            ("var(--font), Inter", Some("Inter")),
            ("monospace", None),
            ("", None),
            (long.as_str(), None),
        ] {
            assert_eq!(font_of(families).as_deref(), font, "{families}");
        }
    }

    #[test]
    fn languages_are_written_the_usual_way() {
        for (text, language) in [
            ("EN-US", Some("en-US")),
            ("zh-hant-tw", Some("zh-Hant-TW")),
            ("de-1996", Some("de-1996")),
            ("ja", Some("ja")),
            ("X-NONE", None),
            ("", None),
            ("a b", None),
            ("é", None),
            ("en-", None),
        ] {
            assert_eq!(language_of(text).as_deref(), language, "{text}");
        }
    }

    #[test]
    fn widths_keep_their_unit() {
        assert_eq!(width_of_attribute("64"), Some(Width::Points(48.0)));
        assert_eq!(width_of_attribute("50%"), Some(Width::Percent(50.0)));
        assert_eq!(width_of_attribute("128*"), Some(Width::Share(128.0)));
        assert_eq!(width_of_attribute("*"), None);
    }
}
