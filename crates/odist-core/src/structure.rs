use crate::{Annotation, Content, Document, Id, Node, NodeKind};
use std::collections::HashSet;
use thiserror::Error;

pub const MAX_CONTAINER_DEPTH: usize = 64;
pub const MAX_TABLE_DEPTH: usize = 8;

const TABLE_LEVELS: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum StructureError {
    #[error("two nodes have the id {0}")]
    DuplicateNode(Id),
    #[error("the node {0} is missing")]
    MissingNode(Id),
    #[error("the node {0} is not part of the tree")]
    UnreachableNode(Id),
    #[error("the node {0} names another parent than the one that holds it")]
    WrongParent(Id),
    #[error("the node {0} may not stand where it is")]
    MisplacedNode(Id),
    #[error("the node {0} has a type, style or content that do not go together")]
    InvalidNode(Id),
    #[error("the node {0} is nested too deeply")]
    TooDeep(Id),
    #[error("the node {0} lacks the content it needs")]
    MissingContent(Id),
    #[error("the document has no text before its notes")]
    MissingBody,
    #[error("the annotation {0} is damaged")]
    InvalidAnnotation(Id),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Depth {
    containers: usize,
    tables: usize,
}

impl Depth {
    pub(crate) fn inside(self, node: &Node) -> Self {
        Self {
            containers: self.containers + usize::from(node.kind != NodeKind::Notes),
            tables: self.tables + usize::from(node.kind == NodeKind::Table),
        }
    }

    pub(crate) fn has_room_for(self, node: &Node) -> bool {
        let levels = match node.kind {
            NodeKind::Notes | NodeKind::Row | NodeKind::Cell => 0,
            NodeKind::Table if self.tables >= MAX_TABLE_DEPTH => return false,
            NodeKind::Table => TABLE_LEVELS,
            _ => usize::from(node.is_container()),
        };
        self.containers + levels <= MAX_CONTAINER_DEPTH
    }
}

impl Node {
    pub(crate) fn is_consistent(&self) -> bool {
        let content_fits = match (&self.kind, &self.content) {
            (NodeKind::Unknown(_), _)
            | (NodeKind::Paragraph, Content::Text(_))
            | (NodeKind::Image | NodeKind::HorizontalLine | NodeKind::Contents, Content::Leaf) => {
                true
            }
            (
                NodeKind::Paragraph
                | NodeKind::Image
                | NodeKind::HorizontalLine
                | NodeKind::Contents,
                _,
            ) => false,
            (_, content) => matches!(content, Content::Children(_)),
        };
        content_fits
            && self.kind.has_valid_name()
            && self.style.is_valid()
            && self
                .text()
                .is_none_or(|text| text.objects_sit_on_their_character())
    }

    pub fn holds_blocks(&self) -> bool {
        self.is_container()
            && matches!(
                self.kind,
                NodeKind::Callout | NodeKind::Cell | NodeKind::Footnote | NodeKind::Unknown(_)
            )
    }
}

pub(crate) fn may_hold(parent: Option<&Node>, kind: &NodeKind) -> bool {
    match kind {
        NodeKind::Row => parent.is_some_and(|parent| parent.kind == NodeKind::Table),
        NodeKind::Cell => parent.is_some_and(|parent| parent.kind == NodeKind::Row),
        NodeKind::Footnote => parent.is_some_and(|parent| parent.kind == NodeKind::Notes),
        NodeKind::Notes => parent.is_none(),
        _ => parent.is_none_or(Node::holds_blocks),
    }
}

impl Document {
    pub fn validate(&self) -> Result<(), StructureError> {
        self.check_that_notes_come_last()?;
        let mut visited = HashSet::with_capacity(self.nodes.size());
        let mut open: Vec<(Option<&Node>, Id, Depth)> = self
            .roots
            .iter()
            .map(|id| (None, *id, Depth::default()))
            .collect();
        while let Some((parent, id, depth)) = open.pop() {
            let node = self.node(id).ok_or(StructureError::MissingNode(id))?;
            if !visited.insert(id) {
                return Err(StructureError::DuplicateNode(id));
            }
            check_node(node, id, parent, depth)?;
            self.check_that_it_is_filled(node)?;
            let within = depth.inside(node);
            open.extend(
                node.children()
                    .iter()
                    .map(|id| (Some(&**node), *id, within)),
            );
        }
        let lost = self.nodes.keys().filter(|id| !visited.contains(id)).min();
        if let Some(lost) = lost {
            return Err(StructureError::UnreachableNode(*lost));
        }
        let damaged = self.annotations.iter().filter(|entry| !is_sound(*entry));
        match damaged.map(|(id, _)| *id).min() {
            Some(id) => Err(StructureError::InvalidAnnotation(id)),
            None => Ok(()),
        }
    }

    pub(crate) fn check_that_it_is_filled(&self, node: &Node) -> Result<(), StructureError> {
        let mut children = node.children().iter().filter_map(|id| self.node(*id));
        let is_filled = match node.kind {
            NodeKind::Cell => children.any(|child| child.kind != NodeKind::Table),
            _ => !node.is_container() || children.next().is_some(),
        };
        if is_filled {
            Ok(())
        } else {
            Err(StructureError::MissingContent(node.id))
        }
    }

    pub(crate) fn check_that_a_body_exists(&self) -> Result<(), StructureError> {
        let first = self.roots.first().and_then(|id| self.node(*id));
        match first {
            Some(node) if node.kind != NodeKind::Notes => Ok(()),
            _ => Err(StructureError::MissingBody),
        }
    }

    fn check_that_notes_come_last(&self) -> Result<(), StructureError> {
        self.check_that_a_body_exists()?;
        let before_the_last = self
            .roots
            .split_last()
            .map_or(&[][..], |(_, before)| before);
        let misplaced = before_the_last.iter().find(|id| {
            self.node(**id)
                .is_some_and(|node| node.kind == NodeKind::Notes)
        });
        misplaced.map_or(Ok(()), |id| Err(StructureError::MisplacedNode(*id)))
    }
}

fn check_node(
    node: &Node,
    id: Id,
    parent: Option<&Node>,
    depth: Depth,
) -> Result<(), StructureError> {
    if node.id != id || !node.is_consistent() {
        return Err(StructureError::InvalidNode(id));
    }
    if node.parent != parent.map(|parent| parent.id) {
        return Err(StructureError::WrongParent(id));
    }
    if !may_hold(parent, &node.kind) {
        return Err(StructureError::MisplacedNode(id));
    }
    if !depth.has_room_for(node) {
        return Err(StructureError::TooDeep(id));
    }
    Ok(())
}

fn is_sound((id, annotation): (&Id, &std::sync::Arc<Annotation>)) -> bool {
    annotation.id == *id && annotation.is_valid()
}
