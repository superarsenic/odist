use crate::key::{Key, Named};
use crate::system::System;
use std::fmt;
use std::str::FromStr;

pub const MAX_STROKES: usize = 4;

const KEYPAD: &str = "num";
const COMMAND_KEY: &str = match System::CURRENT {
    System::Mac => "Cmd",
    System::Other => "Meta",
};
const ALT_KEY: &str = match System::CURRENT {
    System::Mac => "Option",
    System::Other => "Alt",
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Modifiers {
    pub control: bool,
    pub alt: bool,
    pub shift: bool,
    pub command: bool,
}

impl Modifiers {
    pub const NONE: Self = Self {
        control: false,
        alt: false,
        shift: false,
        command: false,
    };
    pub const SHIFT: Self = Self {
        shift: true,
        ..Self::NONE
    };
    pub const CONTROL: Self = Self {
        control: true,
        ..Self::NONE
    };

    pub fn without_shift(self) -> Self {
        Self {
            shift: false,
            ..self
        }
    }

    fn hold(&mut self, name: &str, system: System) -> bool {
        let held = match name.to_ascii_lowercase().as_str() {
            "mod" if system == System::Mac => &mut self.command,
            "mod" | "ctrl" | "control" => &mut self.control,
            "alt" | "option" => &mut self.alt,
            "shift" => &mut self.shift,
            "meta" | "cmd" | "command" | "super" | "win" => &mut self.command,
            _ => return false,
        };
        *held = true;
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Stroke {
    pub modifiers: Modifiers,
    pub key: Key,
}

impl Stroke {
    pub fn read(text: &str, system: System) -> Result<Self, NotAKey> {
        read_stroke(text, system).ok_or_else(|| NotAKey(text.to_owned()))
    }

    pub fn replaces_typing(self) -> bool {
        let is_plain = self.modifiers == Modifiers::NONE;
        let is_shifted = self.modifiers == Modifiers::SHIFT;
        self.key.types_text() && (is_plain || is_shifted) || is_plain && is_writing_key(self.key)
    }
}

fn is_writing_key(key: Key) -> bool {
    matches!(
        key,
        Key::Named(Named::Escape | Named::Enter | Named::Tab | Named::Backspace)
    )
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Shortcut(Vec<Stroke>);

impl Shortcut {
    pub fn read(text: &str, system: System) -> Result<Self, NotAKey> {
        let parts: Vec<&str> = text.split_whitespace().take(MAX_STROKES + 1).collect();
        if parts.is_empty() || parts.len() > MAX_STROKES {
            return Err(NotAKey(text.to_owned()));
        }
        let last = parts.len() - 1;
        parts
            .iter()
            .enumerate()
            .map(|(index, part)| {
                let part = if index < last {
                    without_comma(part)
                } else {
                    part
                };
                read_stroke(part, system)
            })
            .collect::<Option<Vec<_>>>()
            .map(Self)
            .ok_or_else(|| NotAKey(text.to_owned()))
    }

    pub fn strokes(&self) -> &[Stroke] {
        &self.0
    }
}

impl From<Stroke> for Shortcut {
    fn from(stroke: Stroke) -> Self {
        Self(vec![stroke])
    }
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("“{0}” is not a key")]
pub struct NotAKey(pub String);

impl FromStr for Stroke {
    type Err = NotAKey;

    fn from_str(text: &str) -> Result<Self, NotAKey> {
        Self::read(text, System::CURRENT)
    }
}

impl FromStr for Shortcut {
    type Err = NotAKey;

    fn from_str(text: &str) -> Result<Self, NotAKey> {
        Self::read(text, System::CURRENT)
    }
}

fn without_comma(part: &str) -> &str {
    match part.strip_suffix(',') {
        Some(stroke) if !stroke.is_empty() && !stroke.ends_with('+') => stroke,
        _ => part,
    }
}

fn read_stroke(text: &str, system: System) -> Option<Stroke> {
    let (held, name) = match text.strip_suffix('+') {
        Some("") => (None, text),
        Some(held) => (Some(held.strip_suffix('+')?), "+"),
        None => text
            .rsplit_once('+')
            .map_or((None, text), |(held, name)| (Some(held), name)),
    };
    let mut modifiers = Modifiers {
        shift: name.eq_ignore_ascii_case("backtab"),
        ..Modifiers::NONE
    };
    for modifier in held.into_iter().flat_map(|held| held.split('+')) {
        if !modifiers.hold(modifier, system) && !modifier.eq_ignore_ascii_case(KEYPAD) {
            return None;
        }
    }
    Some(Stroke {
        modifiers,
        key: Key::from_name(name)?,
    })
}

impl fmt::Display for Stroke {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Modifiers {
            control,
            alt,
            shift,
            command,
        } = self.modifiers;
        for (held, name) in [
            (command, COMMAND_KEY),
            (control, "Ctrl"),
            (alt, ALT_KEY),
            (shift, "Shift"),
        ] {
            if held {
                write!(formatter, "{name}+")?;
            }
        }
        write!(formatter, "{}", self.key)
    }
}

impl fmt::Display for Shortcut {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, stroke) in self.0.iter().enumerate() {
            if index > 0 {
                formatter.write_str(" ")?;
            }
            write!(formatter, "{stroke}")?;
        }
        Ok(())
    }
}
