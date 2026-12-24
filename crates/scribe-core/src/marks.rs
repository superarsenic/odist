use crate::{AnnotationMark, Id};
use serde_json::Value;
use std::ops::{BitOr, BitOrAssign};
use std::sync::Arc;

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

    const fn excluded(self) -> Self {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ColorChoice {
    Named(NamedColor),
    Exact(Rgb),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CharacterStyleRef {
    Emphasis,
    Strong,
    Code,
    Custom(Id),
}

#[derive(Clone, Debug, PartialEq)]
pub struct InlineObject {
    pub kind: Arc<str>,
    pub data: Value,
}

#[derive(Clone, Debug, Default, PartialEq)]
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
    pub annotations: Arc<[AnnotationMark]>,
}

impl Marks {
    pub fn of(look: Look) -> Self {
        Self {
            look,
            ..Self::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Look;

    #[test]
    fn superscript_and_subscript_exclude_each_other() {
        let raised = Look::BOLD | Look::SUPERSCRIPT;
        let lowered = raised | Look::SUBSCRIPT;
        assert!(lowered.contains(Look::BOLD | Look::SUBSCRIPT));
        assert!(!lowered.contains(Look::SUPERSCRIPT));
    }
}
