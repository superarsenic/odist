use crate::{AnnotationSet, Id};
use serde_json::Value;
use std::borrow::Cow;
use std::ops::{BitOr, BitOrAssign};
use std::sync::Arc;

const CUSTOM_STYLE_PREFIX: &str = "custom:";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Look(u16);

impl Look {
    pub const BOLD: Self = Self(1);
    pub const ITALIC: Self = Self(1 << 1);
    pub const UNDERLINE: Self = Self(1 << 2);
    pub const ALL_CAPS: Self = Self(1 << 3);
    pub const SMALL_CAPS: Self = Self(1 << 4);
    pub const STRIKETHROUGH: Self = Self(1 << 5);
    pub const SUPERSCRIPT: Self = Self(1 << 6);
    pub const SUBSCRIPT: Self = Self(1 << 7);

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    #[must_use]
    pub const fn with(self, added: Self) -> Self {
        Self(self.0 & !added.excluded().0 | added.0)
    }

    #[must_use]
    pub const fn without(self, removed: Self) -> Self {
        Self(self.0 & !removed.0)
    }

    #[must_use]
    pub const fn shared_with(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    pub(crate) const fn united_with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub(crate) const fn differences_from(self, other: Self) -> Self {
        Self(self.0 ^ other.0)
    }

    pub(crate) const fn without_contradiction(self) -> Self {
        if self.contains(Self::SUPERSCRIPT) {
            self.without(Self::SUBSCRIPT)
        } else {
            self
        }
    }

    pub(crate) const fn excluded(self) -> Self {
        if self.contains(Self::SUPERSCRIPT) {
            Self::SUBSCRIPT
        } else if self.contains(Self::SUBSCRIPT) {
            Self::SUPERSCRIPT
        } else {
            Self(0)
        }
    }
}

impl BitOr for Look {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        self.with(other)
    }
}

impl BitOrAssign for Look {
    fn bitor_assign(&mut self, other: Self) {
        *self = self.with(other);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rgb {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NamedColor {
    Grey,
    Red,
    Orange,
    Yellow,
    Green,
    Blue,
    Purple,
}

impl NamedColor {
    pub const ALL: [Self; 7] = [
        Self::Grey,
        Self::Red,
        Self::Orange,
        Self::Yellow,
        Self::Green,
        Self::Blue,
        Self::Purple,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Grey => "grey",
            Self::Red => "red",
            Self::Orange => "orange",
            Self::Yellow => "yellow",
            Self::Green => "green",
            Self::Blue => "blue",
            Self::Purple => "purple",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|color| color.name() == name)
    }
}

impl Rgb {
    pub fn text(self) -> String {
        let Self { red, green, blue } = self;
        format!("#{red:02x}{green:02x}{blue:02x}")
    }

    pub fn from_text(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('#')?;
        if digits.len() != 6 || !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
            return None;
        }
        let channel = |at: usize| u8::from_str_radix(digits.get(at..at + 2)?, 16).ok();
        Some(Self {
            red: channel(0)?,
            green: channel(2)?,
            blue: channel(4)?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ColorChoice {
    Named(NamedColor),
    Exact(Rgb),
}

impl ColorChoice {
    pub fn text(self) -> Cow<'static, str> {
        match self {
            Self::Named(color) => Cow::Borrowed(color.name()),
            Self::Exact(color) => Cow::Owned(color.text()),
        }
    }

    pub fn from_text(text: &str) -> Option<Self> {
        let named = NamedColor::from_name(text).map(Self::Named);
        named.or_else(|| Rgb::from_text(text).map(Self::Exact))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CharacterStyleRef {
    Emphasis,
    Strong,
    Code,
    Custom(Id),
}

impl CharacterStyleRef {
    pub fn name(self) -> Cow<'static, str> {
        Cow::Borrowed(match self {
            Self::Emphasis => "Emphasis",
            Self::Strong => "Strong",
            Self::Code => "Code",
            Self::Custom(id) => return Cow::Owned(format!("{CUSTOM_STYLE_PREFIX}{id}")),
        })
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name.strip_prefix(CUSTOM_STYLE_PREFIX) {
            Some(id) => Id::parse(id).map(Self::Custom),
            None => [Self::Emphasis, Self::Strong, Self::Code]
                .into_iter()
                .find(|style| style.name() == name),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineObject {
    pub kind: Arc<str>,
    pub data: Value,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    pub look: Look,
    pub font: Option<Arc<str>>,
    pub size_tenths: Option<u16>,
    pub color: Option<ColorChoice>,
    pub highlight: Option<ColorChoice>,
    pub style: Option<CharacterStyleRef>,
    pub link: Option<Arc<str>>,
    pub language: Option<Arc<str>>,
    pub object: Option<Arc<InlineObject>>,
    pub annotations: AnnotationSet,
}

impl Marks {
    pub fn of(look: Look) -> Self {
        Self {
            look,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn look_only(&self) -> Self {
        Self {
            link: None,
            object: None,
            annotations: AnnotationSet::default(),
            ..self.clone()
        }
    }

    #[must_use]
    pub fn without_object(&self) -> Self {
        Self {
            object: None,
            ..self.clone()
        }
    }

    #[must_use]
    pub fn with_content_of(&self, other: &Self) -> Self {
        Self {
            link: other.link.clone(),
            language: other.language.clone(),
            object: other.object.clone(),
            annotations: other.annotations.clone(),
            ..self.clone()
        }
    }

    #[must_use]
    pub fn shared_with(&self, other: &Self) -> Self {
        Self {
            look: self.look.shared_with(other.look),
            font: shared(&self.font, &other.font),
            size_tenths: shared(&self.size_tenths, &other.size_tenths),
            color: shared(&self.color, &other.color),
            highlight: shared(&self.highlight, &other.highlight),
            style: shared(&self.style, &other.style),
            link: shared(&self.link, &other.link),
            language: shared(&self.language, &other.language),
            object: shared(&self.object, &other.object),
            annotations: if self.annotations == other.annotations {
                self.annotations.clone()
            } else {
                AnnotationSet::default()
            },
        }
    }
}

fn shared<T: Clone + PartialEq>(one: &Option<T>, other: &Option<T>) -> Option<T> {
    one.as_ref()
        .filter(|value| other.as_ref() == Some(value))
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::{Look, Marks};
    use std::sync::Arc;

    #[test]
    fn superscript_and_subscript_exclude_each_other() {
        let raised = Look::BOLD | Look::SUPERSCRIPT;
        let lowered = raised | Look::SUBSCRIPT;
        assert!(lowered.contains(Look::BOLD | Look::SUBSCRIPT));
        assert!(!lowered.contains(Look::SUPERSCRIPT));
    }

    #[test]
    fn shared_marks_are_those_that_both_have() {
        let large = Marks {
            size_tenths: Some(200),
            font: Some(Arc::from("Inter")),
            ..Marks::of(Look::BOLD | Look::ITALIC)
        };
        let small = Marks {
            size_tenths: Some(80),
            ..large.clone()
        };
        let shared = large.shared_with(&Marks {
            look: Look::ITALIC,
            ..small
        });
        assert_eq!(shared.look, Look::ITALIC);
        assert_eq!(shared.font.as_deref(), Some("Inter"));
        assert_eq!(shared.size_tenths, None);
    }

    #[test]
    fn a_new_look_keeps_link_and_language() {
        let linked = Marks {
            link: Some(Arc::from("https://example.org")),
            language: Some(Arc::from("fr")),
            ..Marks::of(Look::BOLD)
        };
        let changed = Marks::of(Look::ITALIC).with_content_of(&linked);
        assert_eq!(changed.look, Look::ITALIC);
        assert_eq!(changed.link, linked.link);
        assert_eq!(changed.language, linked.language);
        assert_eq!(linked.look_only().link, None);
    }
}
