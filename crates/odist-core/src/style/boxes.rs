use super::character::limited_size;
use super::family::{Step, StyleFamily, StyleKind, cascading};
use crate::{ColorChoice, Id, Look, Marks, NamedColor};
use std::borrow::Cow;
use std::sync::Arc;

const CUSTOM_PREFIX: &str = "custom:";
const LONGEST_LABEL: usize = 200;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BoxStyleRef {
    #[default]
    Note,
    Tip,
    Warning,
    Sidebar,
    ReadAloud,
    Custom(Id),
}

impl BoxStyleRef {
    pub const BUILT_IN: [Self; 5] = [
        Self::Note,
        Self::Tip,
        Self::Warning,
        Self::Sidebar,
        Self::ReadAloud,
    ];

    pub fn name(self) -> Cow<'static, str> {
        Cow::Borrowed(match self {
            Self::Note => "note",
            Self::Tip => "tip",
            Self::Warning => "warning",
            Self::Sidebar => "sidebar",
            Self::ReadAloud => "read-aloud",
            Self::Custom(id) => return Cow::Owned(format!("{CUSTOM_PREFIX}{id}")),
        })
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name.strip_prefix(CUSTOM_PREFIX) {
            Some(id) => Id::parse(id).map(Self::Custom),
            None => Self::BUILT_IN
                .into_iter()
                .find(|style| style.name() == name),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BoxEdge {
    None,
    Start,
    Sides,
    Box,
}

impl BoxEdge {
    pub const ALL: [Self; 4] = [Self::None, Self::Start, Self::Sides, Self::Box];

    pub const fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Start => "start",
            Self::Sides => "sides",
            Self::Box => "box",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|edge| edge.name() == name)
    }
}

cascading!(BoxLook, BoxChanges {
    background: Option<ColorChoice>,
    edge: BoxEdge,
    edge_color: Option<ColorChoice>,
    labelled: bool,
    label: Option<Arc<str>>,
    label_color: Option<ColorChoice>,
    font: Option<Arc<str>>,
    size_tenths: Option<u16>,
    bold: bool,
    italic: bool,
    text_color: Option<ColorChoice>,
});

impl BoxLook {
    pub(super) fn of(color: NamedColor, edge: BoxEdge, labelled: bool) -> Self {
        let color = Some(ColorChoice::Named(color));
        Self {
            background: color,
            edge,
            edge_color: color,
            labelled,
            label: None,
            label_color: color,
            font: None,
            size_tenths: None,
            bold: false,
            italic: false,
            text_color: None,
        }
    }

    pub(super) fn bare() -> Self {
        Self {
            background: None,
            edge_color: None,
            label_color: None,
            ..Self::of(NamedColor::Blue, BoxEdge::None, true)
        }
    }

    pub fn usual() -> Self {
        built_in_look(BoxStyleRef::default())
    }

    #[must_use]
    pub fn colored(self, own: Option<ColorChoice>) -> Self {
        if own.is_none() {
            return self;
        }
        Self {
            background: self.background.and(own),
            edge_color: own,
            label_color: own,
            ..self
        }
    }

    #[must_use]
    pub fn text_within(&self, outer: Marks) -> Marks {
        let mut look = outer.look;
        if self.bold {
            look |= Look::BOLD;
        }
        if self.italic {
            look |= Look::ITALIC;
        }
        Marks {
            look,
            font: self.font.clone().or(outer.font),
            size_tenths: self.size_tenths.or(outer.size_tenths),
            color: self.text_color.or(outer.color),
            ..outer
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BoxStyleKind {}

pub type BoxStyles = StyleFamily<BoxStyleKind>;

impl StyleKind for BoxStyleKind {
    type Key = BoxStyleRef;
    type Look = BoxLook;
    type Changes = BoxChanges;

    const BUILT_IN: &'static [BoxStyleRef] = &BoxStyleRef::BUILT_IN;
    const FALLBACK: Option<BoxStyleRef> = Some(BoxStyleRef::Note);

    fn is_own(key: BoxStyleRef) -> bool {
        matches!(key, BoxStyleRef::Custom(_))
    }

    fn built_in_name(key: BoxStyleRef) -> String {
        readable(&key.name())
    }

    fn within_limits(changes: BoxChanges) -> BoxChanges {
        BoxChanges {
            size_tenths: changes.size_tenths.map(limited_size),
            label: changes
                .label
                .map(|label| label.and_then(|label| one_line(&label))),
            ..changes
        }
    }

    fn layered(above: BoxChanges, below: &BoxChanges) -> BoxChanges {
        above.over(below)
    }

    fn resolved(_: &BoxStyles, base: Option<BoxStyleRef>, chain: &[&BoxChanges]) -> BoxLook {
        let look = built_in_look(base.unwrap_or_default());
        chain
            .iter()
            .fold(look, |look, changes| changes.applied_to(look))
    }

    fn matched(changes: BoxChanges, step: &Step<BoxLook>) -> BoxChanges {
        changes.matched(step, true)
    }
}

fn built_in_look(style: BoxStyleRef) -> BoxLook {
    match style {
        BoxStyleRef::Note | BoxStyleRef::Custom(_) => {
            BoxLook::of(NamedColor::Blue, BoxEdge::Start, true)
        }
        BoxStyleRef::Tip => BoxLook::of(NamedColor::Green, BoxEdge::Start, true),
        BoxStyleRef::Warning => BoxLook::of(NamedColor::Red, BoxEdge::Start, true),
        BoxStyleRef::Sidebar => BoxLook::of(NamedColor::Grey, BoxEdge::Box, false),
        BoxStyleRef::ReadAloud => BoxLook::of(NamedColor::Yellow, BoxEdge::Sides, false),
    }
}

pub(crate) fn one_line(label: &str) -> Option<Arc<str>> {
    let line = label.trim().replace(['\n', '\r', '\t'], " ");
    (!line.is_empty() && line.len() <= LONGEST_LABEL).then(|| line.into())
}

pub(super) fn readable(name: &str) -> String {
    let mut label = name.replace('-', " ");
    if let Some(first) = label.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    label
}
