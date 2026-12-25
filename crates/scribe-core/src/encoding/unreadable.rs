use std::error::Error;
use std::fmt::{Display, Formatter, Result};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unreadable {
    what: &'static str,
    path: Vec<String>,
    is_unknown: bool,
}

impl Unreadable {
    pub(super) fn whole(what: &'static str) -> Self {
        Self {
            what,
            path: Vec::new(),
            is_unknown: false,
        }
    }

    pub(super) fn field(what: &'static str, name: &str) -> Self {
        Self::whole(what).inside(what, name)
    }

    pub(super) fn unknown_field(what: &'static str, name: &str) -> Self {
        Self {
            is_unknown: true,
            ..Self::field(what, name)
        }
    }

    pub(super) fn inside(mut self, what: &'static str, name: &str) -> Self {
        self.path.insert(0, name.to_owned());
        Self { what, ..self }
    }

    pub fn path(&self) -> &[String] {
        &self.path
    }

    pub fn is_unknown_field(&self) -> bool {
        self.is_unknown
    }
}

impl Display for Unreadable {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> Result {
        let (what, path) = (self.what, self.path.join("."));
        match (self.path.is_empty(), self.is_unknown) {
            (true, _) => write!(formatter, "{what} cannot be read"),
            (_, true) => write!(
                formatter,
                "the field \u{201c}{path}\u{201d} of {what} is not known to this version"
            ),
            _ => write!(
                formatter,
                "the field \u{201c}{path}\u{201d} of {what} cannot be read"
            ),
        }
    }
}

impl Error for Unreadable {}
