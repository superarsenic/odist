use crate::{AnnotationSet, Attributes, Id, Text, attribute};
use std::borrow::Cow;
use std::sync::Arc;

pub const MAX_HEADING_LEVEL: u8 = 6;
const CONTENTS_PREFIX: &str = "Contents ";

const CUSTOM_STYLE_PREFIX: &str = "custom:";
const HEADING_PREFIX: &str = "Heading ";

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum NodeKind {
    Paragraph,
    Callout,
    Table,
    Row,
    Cell,
    Image,
    HorizontalLine,
    Contents,
    Notes,
    Footnote,
    Unknown(Arc<str>),
}

impl NodeKind {
    pub const FIELD: &str = "field";

    const KNOWN: [Self; 10] = [
        Self::Paragraph,
        Self::Callout,
        Self::Table,
        Self::Row,
        Self::Cell,
        Self::Image,
        Self::HorizontalLine,
        Self::Contents,
        Self::Notes,
        Self::Footnote,
    ];

    pub fn name(&self) -> &str {
        match self {
            Self::Paragraph => "paragraph",
            Self::Callout => "callout",
            Self::Table => "table",
            Self::Row => "row",
            Self::Cell => "cell",
            Self::Image => "image",
            Self::HorizontalLine => "horizontalLine",
            Self::Contents => "contents",
            Self::Notes => "notes",
            Self::Footnote => "footnote",
            Self::Unknown(name) => name,
        }
    }

    pub fn from_name(name: &str) -> Self {
        Self::known(name).unwrap_or_else(|| Self::Unknown(name.into()))
    }

    pub fn has_no_content(&self) -> bool {
        matches!(self, Self::Image | Self::HorizontalLine | Self::Contents)
    }

    pub(crate) fn has_valid_name(&self) -> bool {
        match self {
            Self::Unknown(name) => !name.is_empty() && Self::known(name).is_none(),
            _ => true,
        }
    }

    fn known(name: &str) -> Option<Self> {
        Self::KNOWN.into_iter().find(|kind| kind.name() == name)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum StyleRef {
    #[default]
    Body,
    Heading(u8),
    Title,
    Subtitle,
    Caption,
    Quote,
    Footnote,
    Contents(u8),
    Custom(Id),
}

impl StyleRef {
    pub fn heading(level: u8) -> Self {
        match level.min(MAX_HEADING_LEVEL) {
            0 => Self::Body,
            level => Self::Heading(level),
        }
    }

    pub fn heading_level(self) -> u8 {
        match self {
            Self::Heading(level) => level,
            _ => 0,
        }
    }

    pub const fn is_of_contents(self) -> bool {
        matches!(self, Self::Contents(_))
    }

    pub fn name(self) -> Cow<'static, str> {
        Cow::Borrowed(match self {
            Self::Body => "Body",
            Self::Title => "Title",
            Self::Subtitle => "Subtitle",
            Self::Caption => "Caption",
            Self::Quote => "Quote",
            Self::Footnote => "Footnote",
            Self::Heading(level) => return Cow::Owned(format!("{HEADING_PREFIX}{level}")),
            Self::Contents(level) => return Cow::Owned(format!("{CONTENTS_PREFIX}{level}")),
            Self::Custom(id) => return Cow::Owned(format!("{CUSTOM_STYLE_PREFIX}{id}")),
        })
    }

    pub fn from_name(name: &str) -> Option<Self> {
        if let Some(id) = name.strip_prefix(CUSTOM_STYLE_PREFIX) {
            return Id::parse(id).map(Self::Custom);
        }
        [
            Self::Body,
            Self::Title,
            Self::Subtitle,
            Self::Caption,
            Self::Quote,
            Self::Footnote,
        ]
        .into_iter()
        .chain((1..=MAX_HEADING_LEVEL).map(Self::Heading))
        .chain((1..=MAX_HEADING_LEVEL).map(Self::Contents))
        .find(|style| style.name() == name)
    }

    pub(crate) fn is_valid(self) -> bool {
        match self {
            Self::Heading(level) | Self::Contents(level) => {
                (1..=MAX_HEADING_LEVEL).contains(&level)
            }
            _ => true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    Text(Text),
    Children(Arc<[Id]>),
    Leaf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub id: Id,
    pub parent: Option<Id>,
    pub kind: NodeKind,
    pub style: StyleRef,
    pub attributes: Attributes,
    pub meta: Attributes,
    pub annotations: AnnotationSet,
    pub content: Content,
}

impl Node {
    pub fn new(kind: NodeKind, content: Content) -> Self {
        Self {
            id: Id::generate(),
            parent: None,
            kind,
            style: StyleRef::default(),
            attributes: Attributes::default(),
            meta: Attributes::default(),
            annotations: AnnotationSet::default(),
            content,
        }
    }

    pub fn paragraph(text: Text) -> Self {
        Self::new(NodeKind::Paragraph, Content::Text(text))
    }

    pub fn horizontal_line() -> Self {
        Self::new(NodeKind::HorizontalLine, Content::Leaf)
    }

    pub fn container(kind: NodeKind) -> Self {
        Self::new(kind, Content::Children(Arc::default()))
    }

    #[must_use]
    pub fn inside(self, parent: impl Into<Option<Id>>) -> Self {
        Self {
            parent: parent.into(),
            ..self
        }
    }

    #[must_use]
    pub fn styled(self, style: StyleRef) -> Self {
        Self { style, ..self }
    }

    pub fn text(&self) -> Option<&Text> {
        match &self.content {
            Content::Text(text) => Some(text),
            Content::Children(_) | Content::Leaf => None,
        }
    }

    pub fn text_length(&self) -> u32 {
        self.text().map_or(0, |text| text.len().0)
    }

    pub fn children(&self) -> &[Id] {
        match &self.content {
            Content::Children(children) => children,
            Content::Text(_) | Content::Leaf => &[],
        }
    }

    pub fn is_container(&self) -> bool {
        matches!(self.content, Content::Children(_))
    }

    pub fn is_field(&self) -> bool {
        matches!(&self.kind, NodeKind::Unknown(name) if **name == *NodeKind::FIELD)
    }

    pub fn is_framed(&self) -> bool {
        let has_title = || {
            let title = self.attributes.get(attribute::CALLOUT_TITLE);
            title.is_some_and(serde_json::Value::is_string)
        };
        self.is_container()
            && match self.kind {
                NodeKind::Callout => true,
                NodeKind::Unknown(_) => has_title(),
                _ => false,
            }
    }

    pub fn is_unknown(&self) -> bool {
        matches!(self.kind, NodeKind::Unknown(_))
    }
}

#[cfg(test)]
mod tests {
    use super::{MAX_HEADING_LEVEL, NodeKind, StyleRef};
    use crate::Id;

    #[test]
    fn style_names_give_back_the_same_style() {
        for level in 0..=MAX_HEADING_LEVEL {
            let style = StyleRef::heading(level);
            assert_eq!(style.heading_level(), level);
            assert_eq!(StyleRef::from_name(&style.name()), Some(style));
        }
        for style in [
            StyleRef::Title,
            StyleRef::Subtitle,
            StyleRef::Caption,
            StyleRef::Quote,
            StyleRef::Footnote,
            StyleRef::Contents(1),
            StyleRef::Contents(6),
            StyleRef::Custom(Id::generate()),
        ] {
            assert_eq!(style.heading_level(), 0);
            assert_eq!(StyleRef::from_name(&style.name()), Some(style));
        }
        assert_eq!(StyleRef::Heading(1).name(), "Heading 1");
        assert_eq!(StyleRef::from_name("Heading 7"), None);
        assert_eq!(StyleRef::from_name("Unknown"), None);
    }

    #[test]
    fn kind_names_give_back_the_same_kind() {
        for kind in NodeKind::KNOWN {
            assert_eq!(NodeKind::from_name(kind.name()), kind);
        }
        let statblock = NodeKind::from_name("acme.ttrpg/statblock");
        assert_eq!(statblock, NodeKind::Unknown("acme.ttrpg/statblock".into()));
        assert!(statblock.has_valid_name());
        assert!(!NodeKind::Unknown("table".into()).has_valid_name());
        assert!(!NodeKind::Unknown("".into()).has_valid_name());
    }
}
