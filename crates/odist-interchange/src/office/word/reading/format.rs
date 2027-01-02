use crate::office::tree::Element;
use odist_core::style::{LineSpacing, LineSpacingRule, TabKind, TabStop, TabStops};
use odist_core::{Alignment, Look, Rgb};
use std::sync::Arc;

const TWENTIETHS: f64 = 20.0;
const LINE_UNITS: f64 = 240.0;
const AUTOMATIC_SPACE: i32 = 280;
const LONGEST_FONT_NAME: usize = 200;
const HALVES: [i32; 2] = [8, 800];
const HIGHLIGHTS: [(&str, u32); 16] = [
    ("black", 0x00_0000),
    ("blue", 0x00_00ff),
    ("cyan", 0x00_ffff),
    ("darkblue", 0x00_0080),
    ("darkcyan", 0x00_8080),
    ("darkgray", 0x80_8080),
    ("darkgreen", 0x00_8000),
    ("darkmagenta", 0x80_0080),
    ("darkred", 0x80_0000),
    ("darkyellow", 0x80_8000),
    ("green", 0x00_ff00),
    ("lightgray", 0xc0_c0c0),
    ("magenta", 0xff_00ff),
    ("red", 0xff_0000),
    ("white", 0xff_ffff),
    ("yellow", 0xff_ff00),
];
pub const REPLACE_OTHERS: &str = "replaceOthers";
pub const COUNT_FROM_INDENT: &str = "countFromIndent";
pub const TOGGLES: [(&str, Look); 5] = [
    ("w:b", Look::BOLD),
    ("w:i", Look::ITALIC),
    ("w:caps", Look::ALL_CAPS),
    ("w:smallCaps", Look::SMALL_CAPS),
    ("w:strike", Look::STRIKETHROUGH),
];

#[derive(Clone, Debug, Default)]
pub struct Theme {
    pub major: Option<Arc<str>>,
    pub minor: Option<Arc<str>>,
}

impl Theme {
    pub fn read(theme: &Element) -> Self {
        let font = |kind| {
            let path = ["a:themeElements", "a:fontScheme", kind, "a:latin"];
            font_name(theme.within(&path)?.attribute("typeface")?)
        };
        Self {
            major: font("a:majorFont"),
            minor: font("a:minorFont"),
        }
    }
}

fn font_name(name: &str) -> Option<Arc<str>> {
    let name = name.trim();
    let is_unusable = |letter: char| letter.is_control() || matches!(letter, '(' | ')');
    let is_name = !name.is_empty() && name.len() <= LONGEST_FONT_NAME;
    (is_name && !name.starts_with('+') && !name.contains(is_unusable)).then(|| name.into())
}

pub fn is_on(switch: &Element) -> bool {
    !matches!(
        switch.attribute("w:val"),
        Some("0" | "false" | "off" | "none")
    )
}

pub fn rgb(text: &str) -> Option<Rgb> {
    let is_hex = text.len() == 6 && text.bytes().all(|byte| byte.is_ascii_hexdigit());
    is_hex.then(|| Rgb::from_text(&format!("#{}", text.to_lowercase())))?
}

pub fn fill_of(shading: &Element) -> Option<Rgb> {
    let is_solid = shading.attribute("w:val") == Some("solid");
    let name = if is_solid { "w:color" } else { "w:fill" };
    rgb(shading.attribute(name)?)
}

pub fn twentieths(text: &str) -> Option<i32> {
    let text = text.trim();
    let units = [
        ("pt", TWENTIETHS),
        ("in", 1440.0),
        ("cm", 1440.0 / 2.54),
        ("mm", 1440.0 / 25.4),
        ("pc", 240.0),
        ("pi", 240.0),
    ];
    let found = units.iter().find_map(|(unit, size)| {
        let number: f64 = text.strip_suffix(unit)?.parse().ok()?;
        Some(number * size)
    });
    let number = found.or_else(|| text.parse().ok())?;
    number.is_finite().then_some(number.round() as i32)
}

pub fn points(twentieths: i32) -> f64 {
    f64::from(twentieths) / TWENTIETHS
}

fn length(element: &Element, names: &[&str]) -> Option<i32> {
    let found = names.iter().find_map(|name| element.attribute(name));
    found.and_then(twentieths)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextFormat {
    pub toggles: [Option<bool>; TOGGLES.len()],
    pub is_underlined: Option<bool>,
    pub position: Option<Look>,
    pub font: Option<Arc<str>>,
    pub half_points: Option<i32>,
    pub color: Option<Option<Rgb>>,
    pub background: Option<Option<Rgb>>,
    pub language: Option<Arc<str>>,
    pub is_hidden: Option<bool>,
}

impl TextFormat {
    pub fn read(properties: Option<&Element>, theme: &Theme) -> Self {
        let mut format = Self::default();
        let Some(properties) = properties else {
            return format;
        };
        for property in properties.elements() {
            let value = property.attribute("w:val");
            let toggle = TOGGLES
                .iter()
                .position(|(name, _)| *name == &*property.name);
            if let Some(toggle) = toggle {
                format.toggles[toggle] = Some(is_on(property));
                continue;
            }
            match &*property.name {
                "w:dstrike" if is_on(property) => format.toggles[4] = Some(true),
                "w:u" => format.is_underlined = Some(is_on(property)),
                "w:vertAlign" => {
                    format.position = Some(match value {
                        Some("superscript") => Look::SUPERSCRIPT,
                        Some("subscript") => Look::SUBSCRIPT,
                        _ => Look::default(),
                    });
                }
                "w:rFonts" => {
                    let of_theme = property.attribute("w:asciiTheme");
                    let of_theme = of_theme.or_else(|| property.attribute("w:hAnsiTheme"));
                    let of_theme = of_theme.and_then(|name| {
                        if name.starts_with("major") {
                            theme.major.clone()
                        } else {
                            theme.minor.clone()
                        }
                    });
                    let named = property.attribute("w:ascii");
                    let named = named.or_else(|| property.attribute("w:hAnsi"));
                    let font = of_theme.or_else(|| named.and_then(font_name));
                    format.font = font.or(format.font);
                }
                "w:sz" => {
                    let [least, most] = HALVES;
                    let halves = value.and_then(|value| {
                        let points = value.strip_suffix("pt");
                        let points = points.and_then(|points| points.parse::<f64>().ok());
                        points
                            .map(|points| points * 2.0)
                            .or_else(|| value.parse().ok())
                    });
                    let halves = halves.filter(|halves| halves.is_finite());
                    format.half_points = halves.map(|halves| (halves as i32).clamp(least, most));
                }
                "w:color" => format.color = Some(value.and_then(rgb)),
                "w:highlight" => format.background = Some(value.and_then(highlight)),
                "w:shd" if format.background.is_none() => {
                    let fill = fill_of(property);
                    format.background = Some(fill.filter(|fill| *fill != rgb_of(0xff_ffff)));
                }
                "w:lang" => format.language = value.and_then(crate::html::language_of),
                "w:vanish" => format.is_hidden = Some(is_on(property)),
                _ => {}
            }
        }
        format
    }

    pub fn beneath(&self, above: &Self) -> Self {
        let mut toggles = self.toggles;
        for (beneath, above) in toggles.iter_mut().zip(above.toggles) {
            *beneath = above.or(*beneath);
        }
        Self {
            toggles,
            is_underlined: above.is_underlined.or(self.is_underlined),
            position: above.position.or(self.position),
            font: above.font.clone().or_else(|| self.font.clone()),
            half_points: above.half_points.or(self.half_points),
            color: above.color.or(self.color),
            background: above.background.or(self.background),
            language: above.language.clone().or_else(|| self.language.clone()),
            is_hidden: above.is_hidden.or(self.is_hidden),
        }
    }

    pub fn beneath_style(&self, style: &Self) -> Self {
        let mut format = self.beneath(style);
        for (index, toggle) in format.toggles.iter_mut().enumerate() {
            if style.toggles[index] == Some(true) && self.toggles[index] == Some(true) {
                *toggle = Some(false);
            }
        }
        format
    }

    pub fn look(&self) -> Look {
        let mut look = self.position.unwrap_or_default();
        for ((_, wanted), is_on) in TOGGLES.iter().zip(self.toggles) {
            if is_on == Some(true) {
                look |= *wanted;
            }
        }
        if self.is_underlined == Some(true) {
            look |= Look::UNDERLINE;
        }
        look
    }
}

fn rgb_of(value: u32) -> Rgb {
    let [_, red, green, blue] = value.to_be_bytes();
    Rgb { red, green, blue }
}

fn highlight(name: &str) -> Option<Rgb> {
    let name = name.to_lowercase();
    let mut known = HIGHLIGHTS.iter();
    let found = known.find(|(known, _)| *known == name);
    found
        .map(|(_, color)| rgb_of(*color))
        .filter(|color| *color != rgb_of(0xff_ffff))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Line {
    pub rule: LineSpacingRule,
    pub value: i32,
}

impl Line {
    pub fn spacing(self) -> LineSpacing {
        let units = if self.rule == LineSpacingRule::Proportional {
            LINE_UNITS
        } else {
            TWENTIETHS
        };
        let [least, most] = self.rule.limits();
        LineSpacing {
            rule: self.rule,
            value: (f64::from(self.value) / units).clamp(least, most),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParagraphFormat {
    pub alignment: Option<Alignment>,
    pub before: Option<i32>,
    pub after: Option<i32>,
    pub line: Option<Line>,
    pub start: Option<i32>,
    pub end: Option<i32>,
    pub first_line: Option<i32>,
    pub tabs: Tabs,
    pub keeps_with_next: Option<bool>,
    pub starts_page: Option<bool>,
    pub joins_same_style: Option<bool>,
    pub list: Option<u32>,
    pub level: Option<u8>,
    pub outline: Option<u8>,
    pub has_line: Option<bool>,
    pub is_rtl: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tabs {
    changes: Vec<(i32, Option<TabKind>)>,
    replace_others: bool,
    count_from_indent: bool,
}

impl Tabs {
    fn read(tabs: &Element) -> Self {
        let is_set = |name| tabs.attribute(name) == Some("1");
        let change = |tab: &Element| {
            let kind = match tab.attribute("w:val")? {
                "left" | "start" | "num" => Some(TabKind::Start),
                "center" => Some(TabKind::Center),
                "right" | "end" => Some(TabKind::End),
                "decimal" => Some(TabKind::Decimal),
                "clear" => None,
                _ => return None,
            };
            Some((length(tab, &["w:pos"])?, kind))
        };
        Self {
            changes: tabs.all("w:tab").filter_map(change).collect(),
            replace_others: is_set(REPLACE_OTHERS),
            count_from_indent: is_set(COUNT_FROM_INDENT),
        }
    }

    fn beneath(&self, above: &Self) -> Self {
        if above.replace_others {
            return above.clone();
        }
        let changes = self.changes.iter().chain(&above.changes);
        Self {
            changes: changes.copied().collect(),
            ..self.clone()
        }
    }
}

impl ParagraphFormat {
    pub fn read(properties: Option<&Element>) -> Self {
        let mut format = Self::default();
        let Some(properties) = properties else {
            return format;
        };
        let rtl = properties.child("w:bidi");
        format.is_rtl = rtl.map(is_on);
        for property in properties.elements() {
            let value = property.attribute("w:val");
            match &*property.name {
                "w:jc" => {
                    format.alignment = Some(match value {
                        Some("center") => Alignment::Center,
                        Some("right" | "end") => Alignment::End,
                        Some("both" | "distribute") => Alignment::Justify,
                        _ => Alignment::Start,
                    });
                }
                "w:spacing" => format.read_spacing(property),
                "w:ind" => {
                    format.start = length(property, &["w:start", "w:left"]);
                    format.end = length(property, &["w:end", "w:right"]);
                    let hanging = length(property, &["w:hanging"]);
                    let hanging = hanging.map(i32::saturating_neg);
                    format.first_line = hanging.or_else(|| length(property, &["w:firstLine"]));
                }
                "w:tabs" => format.tabs = Tabs::read(property),
                "w:keepNext" => format.keeps_with_next = Some(is_on(property)),
                "w:pageBreakBefore" => format.starts_page = Some(is_on(property)),
                "w:contextualSpacing" => format.joins_same_style = Some(is_on(property)),
                "w:numPr" => {
                    let list = property.child("w:numId");
                    format.list = list.and_then(|list| list.number("w:val"));
                    let level = property.child("w:ilvl");
                    format.level = level.and_then(|level| level.number("w:val"));
                }
                "w:outlineLvl" => format.outline = property.number("w:val"),
                "w:pBdr" => {
                    let drawn = |name| {
                        let line = property.child(name);
                        line.is_some_and(|line| {
                            !matches!(line.attribute("w:val"), Some("nil" | "none"))
                        })
                    };
                    format.has_line = Some(drawn("w:bottom") || drawn("w:top"));
                }
                _ => {}
            }
        }
        format
    }

    fn read_spacing(&mut self, spacing: &Element) {
        let is_automatic = |name| {
            let value = spacing.attribute(name);
            value.is_some_and(|value| matches!(value, "1" | "true" | "on"))
        };
        let space = |name, automatic| {
            if is_automatic(automatic) {
                Some(AUTOMATIC_SPACE)
            } else {
                length(spacing, &[name])
            }
        };
        self.before = space("w:before", "w:beforeAutospacing");
        self.after = space("w:after", "w:afterAutospacing");
        let value = length(spacing, &["w:line"]).filter(|value| *value > 0);
        self.line = value.map(|value| Line {
            rule: match spacing.attribute("w:lineRule") {
                Some("exact") => LineSpacingRule::Exactly,
                Some("atLeast") => LineSpacingRule::AtLeast,
                Some("leading") => LineSpacingRule::Leading,
                _ => LineSpacingRule::Proportional,
            },
            value,
        });
    }

    pub fn beneath(&self, above: &Self) -> Self {
        Self {
            alignment: above.alignment.or(self.alignment),
            before: above.before.or(self.before),
            after: above.after.or(self.after),
            line: above.line.or(self.line),
            start: above.start.or(self.start),
            end: above.end.or(self.end),
            first_line: above.first_line.or(self.first_line),
            tabs: self.tabs.beneath(&above.tabs),
            keeps_with_next: above.keeps_with_next.or(self.keeps_with_next),
            starts_page: above.starts_page.or(self.starts_page),
            joins_same_style: above.joins_same_style.or(self.joins_same_style),
            list: above.list.or(self.list),
            level: above.level.or(self.level),
            outline: above.outline.or(self.outline),
            has_line: above.has_line.or(self.has_line),
            is_rtl: above.is_rtl.or(self.is_rtl),
        }
    }

    pub fn tab_stops(&self) -> TabStops {
        let indent = if self.tabs.count_from_indent {
            points(self.start.unwrap_or(0))
        } else {
            0.0
        };
        let mut stops = TabStops::default();
        for (place, kind) in &self.tabs.changes {
            let at = points(*place) + indent;
            stops = match kind {
                Some(kind) => stops.with(TabStop { at, kind: *kind }),
                None => stops.without(at),
            };
        }
        stops
    }

    pub fn shown_alignment(&self) -> Alignment {
        self.alignment.unwrap_or_default()
    }
}
