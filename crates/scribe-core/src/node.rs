use crate::{AnnotationMark, Attributes, Id, Text};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum NodeKind {
    Paragraph,
    Callout,
    Table,
    Row,
    Cell,
    Image,
    Notes,
    Footnote,
    Unknown(Arc<str>),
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
    Custom(Id),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    Text(Text),
    Children(Arc<[Id]>),
    Leaf,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub id: Id,
    pub parent: Option<Id>,
    pub kind: NodeKind,
    pub style: StyleRef,
    pub attributes: Attributes,
    pub meta: Attributes,
    pub annotations: Arc<[AnnotationMark]>,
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
            annotations: Arc::default(),
            content,
        }
    }

    pub fn paragraph(text: Text) -> Self {
        Self::new(NodeKind::Paragraph, Content::Text(text))
    }

    pub fn text(&self) -> Option<&Text> {
        match &self.content {
            Content::Text(text) => Some(text),
            Content::Children(_) | Content::Leaf => None,
        }
    }

    pub fn children(&self) -> &[Id] {
        match &self.content {
            Content::Children(children) => children,
            Content::Text(_) | Content::Leaf => &[],
        }
    }
}
