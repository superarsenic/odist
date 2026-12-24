use super::family::numbered_until_free;
use crate::{ColorChoice, Id, NamedColor, Rgb};
use std::array::from_fn;
use std::borrow::Cow;
use std::sync::{Arc, LazyLock};

pub const MAX_BORDER_WIDTH: f64 = 20.0;

const THIN: f64 = 0.5;
const MEDIUM: f64 = 1.0;
const STRONG: f64 = 1.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LineStyle {
    None,
    Solid,
    Dashed,
    Dotted,
    Double,
}

impl LineStyle {
    pub const ALL: [Self; 5] = [
        Self::None,
        Self::Solid,
        Self::Dashed,
        Self::Dotted,
        Self::Double,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Solid => "solid",
            Self::Dashed => "dashed",
            Self::Dotted => "dotted",
            Self::Double => "double",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|style| style.name() == name)
    }
}

pub(crate) fn number_up_to(text: &str, most: f64) -> Option<f64> {
    let number = text.parse::<f64>().ok();
    number
        .filter(|number| number.is_finite() && *number >= 0.0)
        .map(|number| number.min(most))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BorderLine {
    pub style: LineStyle,
    pub width: f64,
    pub color: Option<Rgb>,
}

impl BorderLine {
    pub const HAIRLINE: Self = Self::solid(0.0, None);
    pub const NONE: Self = Self {
        style: LineStyle::None,
        ..Self::HAIRLINE
    };

    pub fn is_drawn(self) -> bool {
        self.style != LineStyle::None
    }

    pub fn from_text(text: &str) -> Option<Self> {
        let mut words = text.split(' ');
        let style = words.next().and_then(LineStyle::from_name)?;
        if style == LineStyle::None {
            return Some(Self::NONE);
        }
        let width = words
            .next()
            .and_then(|word| number_up_to(word, MAX_BORDER_WIDTH));
        Some(Self {
            style,
            width: width.unwrap_or_default(),
            color: words.next().and_then(Rgb::from_text),
        })
    }

    pub fn text(self) -> String {
        let name = self.style.name();
        if !self.is_drawn() {
            return name.to_owned();
        }
        let width = self.width.clamp(0.0, MAX_BORDER_WIDTH);
        let color = self.color.map(|color| format!(" {}", color.text()));
        format!("{name} {width:.2}{}", color.unwrap_or_default())
    }

    const fn solid(width: f64, color: Option<Rgb>) -> Self {
        Self {
            style: LineStyle::Solid,
            width,
            color,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shading {
    None,
    Color(ColorChoice),
}

impl Shading {
    const NONE_NAME: &str = "none";

    pub fn color(self) -> Option<ColorChoice> {
        match self {
            Self::None => None,
            Self::Color(color) => Some(color),
        }
    }

    pub fn from_text(text: &str) -> Option<Self> {
        if text == Self::NONE_NAME {
            return Some(Self::None);
        }
        ColorChoice::from_text(text).map(Self::Color)
    }

    pub fn text(self) -> Cow<'static, str> {
        self.color()
            .map_or(Cow::Borrowed(Self::NONE_NAME), ColorChoice::text)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TablePart {
    Whole,
    StripedColumns,
    StripedRows,
    LastColumn,
    FirstColumn,
    TotalRow,
    HeaderRow,
}

impl TablePart {
    pub const ALL: [Self; 7] = [
        Self::Whole,
        Self::StripedColumns,
        Self::StripedRows,
        Self::LastColumn,
        Self::FirstColumn,
        Self::TotalRow,
        Self::HeaderRow,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Whole => "whole",
            Self::StripedColumns => "columns",
            Self::StripedRows => "rows",
            Self::LastColumn => "last",
            Self::FirstColumn => "first",
            Self::TotalRow => "total",
            Self::HeaderRow => "header",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|part| part.name() == name)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PartLines {
    pub top: Option<BorderLine>,
    pub right: Option<BorderLine>,
    pub bottom: Option<BorderLine>,
    pub left: Option<BorderLine>,
    pub inside_horizontal: Option<BorderLine>,
    pub inside_vertical: Option<BorderLine>,
}

impl PartLines {
    const fn everywhere(line: BorderLine) -> Self {
        Self {
            top: Some(line),
            right: Some(line),
            bottom: Some(line),
            left: Some(line),
            inside_horizontal: Some(line),
            inside_vertical: Some(line),
        }
    }

    fn outer_rules(line: BorderLine) -> Self {
        Self {
            top: Some(line),
            bottom: Some(line),
            ..Self::default()
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PartLook {
    pub shading: Option<Shading>,
    pub bold: bool,
    pub italic: bool,
    pub lines: PartLines,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TableStyle {
    parts: [PartLook; TablePart::ALL.len()],
    pub header: bool,
    pub striped: bool,
}

impl TableStyle {
    pub fn own(&self, part: TablePart) -> &PartLook {
        &self.parts[part as usize]
    }

    pub fn own_mut(&mut self, part: TablePart) -> &mut PartLook {
        &mut self.parts[part as usize]
    }

    pub fn look(&self, part: TablePart) -> &PartLook {
        let own = self.own(part);
        if *own == PartLook::default() {
            &USUAL_LOOKS[part as usize]
        } else {
            own
        }
    }
}

static USUAL_LOOKS: LazyLock<[PartLook; TablePart::ALL.len()]> = LazyLock::new(|| {
    from_fn(|index| match TablePart::ALL[index] {
        TablePart::Whole => PartLook::default(),
        TablePart::StripedColumns | TablePart::StripedRows => shaded(NamedColor::Grey),
        TablePart::LastColumn | TablePart::FirstColumn | TablePart::HeaderRow => bold(),
        TablePart::TotalRow => PartLook {
            lines: PartLines {
                top: Some(BorderLine::solid(STRONG, None)),
                ..PartLines::default()
            },
            ..bold()
        },
    })
});

fn bold() -> PartLook {
    PartLook {
        bold: true,
        ..PartLook::default()
    }
}

fn shaded(color: NamedColor) -> PartLook {
    PartLook {
        shading: Some(Shading::Color(ColorChoice::Named(color))),
        ..PartLook::default()
    }
}

struct Accent {
    tint: NamedColor,
    fill: Rgb,
    line: Option<Rgb>,
}

impl Accent {
    const fn of(tint: NamedColor, red: u8, green: u8, blue: u8) -> Self {
        let fill = Rgb { red, green, blue };
        Self {
            tint,
            fill,
            line: Some(fill),
        }
    }
}

const ACCENTS: [Accent; 6] = [
    Accent {
        line: None,
        ..Accent::of(NamedColor::Grey, 0x59, 0x59, 0x59)
    },
    Accent::of(NamedColor::Blue, 0x1f, 0x5f, 0xbf),
    Accent::of(NamedColor::Green, 0x2e, 0x7d, 0x32),
    Accent::of(NamedColor::Orange, 0xc5, 0x5a, 0x11),
    Accent::of(NamedColor::Red, 0xc0, 0x00, 0x00),
    Accent::of(NamedColor::Purple, 0x70, 0x30, 0xa0),
];

fn emphasized(color: Option<Rgb>) -> TableStyle {
    let mut style = TableStyle {
        header: true,
        ..TableStyle::default()
    };
    for part in [
        TablePart::HeaderRow,
        TablePart::FirstColumn,
        TablePart::LastColumn,
        TablePart::TotalRow,
    ] {
        style.own_mut(part).bold = true;
    }
    style.own_mut(TablePart::TotalRow).lines.top = Some(BorderLine::solid(STRONG, color));
    style
}

fn grid() -> TableStyle {
    let mut style = TableStyle::default();
    style.own_mut(TablePart::Whole).lines = PartLines::everywhere(BorderLine::HAIRLINE);
    *style.own_mut(TablePart::HeaderRow) = shaded(NamedColor::Grey);
    style
}

fn book() -> TableStyle {
    let mut style = emphasized(None);
    let medium = Some(BorderLine::solid(MEDIUM, None));
    let strong = BorderLine::solid(STRONG, None);
    style.own_mut(TablePart::Whole).lines = PartLines::outer_rules(strong);
    style.own_mut(TablePart::HeaderRow).lines.bottom = medium;
    style.own_mut(TablePart::TotalRow).lines.top = medium;
    style
}

fn tinted_stripes(mut style: TableStyle, accent: &Accent) -> TableStyle {
    *style.own_mut(TablePart::StripedRows) = shaded(accent.tint);
    *style.own_mut(TablePart::StripedColumns) = shaded(accent.tint);
    style
}

fn header_bar(accent: &Accent) -> TableStyle {
    let mut style = tinted_stripes(emphasized(accent.line), accent);
    style.own_mut(TablePart::Whole).lines = PartLines {
        inside_vertical: None,
        ..PartLines::everywhere(BorderLine::solid(THIN, accent.line))
    };
    let fill = Shading::Color(ColorChoice::Exact(accent.fill));
    style.own_mut(TablePart::HeaderRow).shading = Some(fill);
    style
}

fn stripes(accent: &Accent) -> TableStyle {
    let mut style = header_bar(accent);
    let rule = BorderLine::solid(MEDIUM, accent.line);
    style.own_mut(TablePart::Whole).lines = PartLines::outer_rules(rule);
    style.striped = true;
    style
}

fn lines(accent: &Accent) -> TableStyle {
    let mut style = tinted_stripes(emphasized(accent.line), accent);
    style.own_mut(TablePart::Whole).lines = PartLines {
        inside_horizontal: Some(BorderLine::solid(THIN, accent.line)),
        ..PartLines::outer_rules(BorderLine::solid(MEDIUM, accent.line))
    };
    let strong = BorderLine::solid(STRONG, accent.line);
    style.own_mut(TablePart::HeaderRow).lines.bottom = Some(strong);
    style
}

fn soft_grid(accent: &Accent) -> TableStyle {
    let mut style = lines(accent);
    let thin = BorderLine::solid(THIN, accent.line);
    style.own_mut(TablePart::Whole).lines = PartLines::everywhere(thin);
    style.own_mut(TablePart::HeaderRow).shading = shaded(accent.tint).shading;
    style
}

#[derive(Clone, Debug, PartialEq)]
pub struct BuiltInTableStyle {
    pub key: String,
    pub style: Arc<TableStyle>,
}

type Make = fn(&Accent) -> TableStyle;

static DEFAULT_STYLE: LazyLock<Arc<TableStyle>> = LazyLock::new(|| Arc::new(grid()));

static BUILT_IN_STYLES: LazyLock<Vec<BuiltInTableStyle>> = LazyLock::new(|| {
    let named = |key: String, style| BuiltInTableStyle {
        key,
        style: Arc::new(style),
    };
    let mut styles = vec![
        BuiltInTableStyle {
            key: String::new(),
            style: Arc::clone(&DEFAULT_STYLE),
        },
        named("plain".to_owned(), emphasized(None)),
        named("book".to_owned(), book()),
    ];
    let families: [(&str, Make); 4] = [
        ("header", header_bar),
        ("stripes", stripes),
        ("lines", lines),
        ("grid", soft_grid),
    ];
    for (family, make) in families {
        let of_family = |accent: &Accent| {
            let key = format!("{}-{family}", accent.tint.name());
            named(key, make(accent))
        };
        styles.extend(ACCENTS.iter().map(of_family));
    }
    styles
});

pub fn built_in_table_styles() -> &'static [BuiltInTableStyle] {
    &BUILT_IN_STYLES
}

#[derive(Clone, Debug, PartialEq)]
struct OwnTableStyle {
    id: Id,
    name: String,
    style: Arc<TableStyle>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TableStyles(Vec<OwnTableStyle>);

impl TableStyles {
    pub fn own(&self) -> impl Iterator<Item = Id> {
        self.0.iter().map(|own| own.id)
    }

    pub fn name(&self, id: Id) -> Option<&str> {
        self.find(id).map(|own| own.name.as_str())
    }

    pub fn style(&self, key: &str) -> &Arc<TableStyle> {
        if let Some(own) = Id::parse(key).and_then(|id| self.find(id)) {
            return &own.style;
        }
        BUILT_IN_STYLES
            .iter()
            .find(|style| style.key == key)
            .map_or(&DEFAULT_STYLE, |style| &style.style)
    }

    pub fn add(&mut self, id: Id, name: &str, style: TableStyle) -> bool {
        if self.find(id).is_some() {
            return false;
        }
        self.0.push(OwnTableStyle {
            id,
            name: self.free_name(name, id),
            style: Arc::new(style),
        });
        true
    }

    pub fn set(&mut self, id: Id, style: TableStyle) -> bool {
        let own = self.0.iter_mut().find(|own| own.id == id);
        own.map(|own| own.style = Arc::new(style)).is_some()
    }

    pub fn rename(&mut self, id: Id, name: &str) -> bool {
        let name = (!name.trim().is_empty()).then(|| self.free_name(name, id));
        let own = self.0.iter_mut().find(|own| own.id == id);
        own.zip(name).map(|(own, name)| own.name = name).is_some()
    }

    pub fn remove(&mut self, id: Id) -> bool {
        let count = self.0.len();
        self.0.retain(|own| own.id != id);
        self.0.len() < count
    }

    fn find(&self, id: Id) -> Option<&OwnTableStyle> {
        self.0.iter().find(|own| own.id == id)
    }

    fn free_name(&self, wanted: &str, id: Id) -> String {
        numbered_until_free(wanted, |name| {
            self.0.iter().any(|own| own.id != id && own.name == name)
        })
    }
}
