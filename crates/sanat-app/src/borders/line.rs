#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rgb(pub u32);

impl Rgb {
    pub fn from_code(code: &str) -> Option<Self> {
        let digits = code.trim();
        let digits = digits.strip_prefix('#').unwrap_or(digits);
        let is_code = digits.len() == 6 && digits.bytes().all(|byte| byte.is_ascii_hexdigit());
        if !is_code {
            return None;
        }
        u32::from_str_radix(digits, 16).ok().map(Self)
    }

    pub fn code(self) -> String {
        format!("#{:06x}", self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LineKind {
    Solid,
    Dashed,
    Dotted,
    Double,
    NoLine,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BorderLine {
    pub kind: LineKind,
    pub width: f64,
    pub color: Option<Rgb>,
}

impl BorderLine {
    pub const NO_LINE: Self = Self {
        kind: LineKind::NoLine,
        width: 0.0,
        color: None,
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BorderChange {
    Everything,
    Missing,
    Kind,
    Width,
    Color,
}

impl BorderChange {
    pub fn apply(self, line: BorderLine, pen: BorderLine) -> BorderLine {
        if self == Self::Everything || line.kind == LineKind::NoLine {
            return pen;
        }
        match self {
            Self::Kind => BorderLine {
                kind: pen.kind,
                ..line
            },
            Self::Width => BorderLine {
                width: pen.width,
                ..line
            },
            Self::Color => BorderLine {
                color: pen.color,
                ..line
            },
            Self::Missing | Self::Everything => line,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SharedLook {
    pub kind: Option<LineKind>,
    pub width: Option<f64>,
    pub color: Option<Option<Rgb>>,
}

impl SharedLook {
    pub fn of(lines: impl IntoIterator<Item = BorderLine>) -> Self {
        let mut lines = lines.into_iter();
        let Some(first) = lines.next() else {
            return Self::default();
        };
        let mut look = Self {
            kind: Some(first.kind),
            width: Some(first.width).filter(|width| *width > 0.0),
            color: Some(first.color),
        };
        for line in lines {
            look.kind = look.kind.filter(|kind| *kind == line.kind);
            look.width = look.width.filter(|width| *width == line.width);
            look.color = look.color.filter(|color| *color == line.color);
        }
        look
    }
}
