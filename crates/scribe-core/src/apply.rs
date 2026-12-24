use crate::structure::{Depth, may_hold};
use crate::text::merged;
use crate::{
    Annotation, ApplyError, CharOffset, Content, Document, Id, MarkRun, Node, NodeKind, Operation,
    Place, Text, Transaction,
};
use serde_json::Value;
use std::sync::Arc;

const MAX_DETAIL_NAME: usize = 200;
const MAX_DETAIL_VALUE: usize = 10_000;

impl Document {
    pub fn apply(&self, transaction: &Transaction) -> Result<Self, ApplyError> {
        let mut changed = self.clone();
        for operation in &transaction.operations {
            changed = changed.performing(operation)?;
        }
        changed.check_what_was_touched(&transaction.operations)?;
        debug_assert!(
            changed.validate().is_ok() || self.validate().is_err(),
            "a transaction damaged the document: {:?}",
            changed.validate()
        );
        Ok(changed)
    }

    pub fn apply_operation(&self, operation: &Operation) -> Result<Self, ApplyError> {
        self.clone().performing(operation)
    }

    fn performing(self, operation: &Operation) -> Result<Self, ApplyError> {
        match operation {
            Operation::InsertText { node, offset, text } => {
                self.inserting_text(*node, *offset, text)
            }
            Operation::DeleteText { node, offset, text } => {
                self.deleting_text(*node, *offset, text)
            }
            Operation::FormatText {
                node,
                offset,
                from,
                to,
            } => self.formatting_text(*node, *offset, from, to),
            Operation::InsertNode { after, node } => self.inserting_node(*after, node),
            Operation::RemoveNode { after, node } => self.removing_node(*after, node),
            Operation::MoveNode {
                node,
                from_parent,
                from_after,
                to_parent,
                to_after,
            } => {
                let from = Place {
                    parent: *from_parent,
                    after: *from_after,
                };
                let to = Place {
                    parent: *to_parent,
                    after: *to_after,
                };
                self.moving_node(*node, from, to)
            }
            Operation::SetStyle { node, from, to } => {
                if !to.is_valid() {
                    return Err(ApplyError::InvalidStructure);
                }
                self.editing(*node, |node| exchange(&mut node.style, from, to))
            }
            Operation::SetAttribute {
                node,
                name,
                from,
                to,
            } => self.editing(*node, |node| {
                check_name(name)?;
                check_change(node.attributes.get(name), from.as_ref(), to.as_ref())?;
                node.attributes = node.attributes.with(name, to.clone());
                Ok(())
            }),
            Operation::SetDetail { name, from, to } => {
                self.setting_detail(name, from.as_ref(), to.as_ref())
            }
            Operation::SetNodeAnnotations { node, from, to } => {
                self.editing(*node, |node| exchange(&mut node.annotations, from, to))
            }
            Operation::InsertAnnotation(annotation) => self.inserting_annotation(annotation),
            Operation::RemoveAnnotation(annotation) => self.removing_annotation(annotation),
            Operation::ChangeAnnotation { from, to } => self.changing_annotation(from, to),
        }
    }

    fn editing(
        mut self,
        id: Id,
        edit: impl FnOnce(&mut Node) -> Result<(), ApplyError>,
    ) -> Result<Self, ApplyError> {
        let mut node = Node::clone(self.node(id).ok_or(ApplyError::NodeNotFound)?);
        edit(&mut node)?;
        self.nodes.insert_mut(id, Arc::new(node));
        Ok(self)
    }

    fn editing_text(
        self,
        id: Id,
        edit: impl FnOnce(&Text) -> Result<Text, ApplyError>,
    ) -> Result<Self, ApplyError> {
        self.editing(id, |node| {
            let text = node.text().ok_or(ApplyError::InvalidStructure)?;
            node.content = Content::Text(edit(text)?);
            Ok(())
        })
    }

    fn inserting_text(self, id: Id, offset: CharOffset, new: &Text) -> Result<Self, ApplyError> {
        self.editing_text(id, |text| {
            if new.is_empty() {
                return Err(ApplyError::EmptyOperation);
            }
            if !new.objects_sit_on_their_character() {
                return Err(ApplyError::InvalidStructure);
            }
            text.replaced(offset, offset, new)
                .ok_or(ApplyError::OffsetOutOfRange)
        })
    }

    fn deleting_text(self, id: Id, offset: CharOffset, old: &Text) -> Result<Self, ApplyError> {
        self.editing_text(id, |text| {
            let end = end_of(offset, old.len().0)?;
            let found = text
                .slice(offset, end)
                .ok_or(ApplyError::OffsetOutOfRange)?;
            if found != *old {
                return Err(ApplyError::ContentMismatch);
            }
            text.replaced(offset, end, &Text::default())
                .ok_or(ApplyError::OffsetOutOfRange)
        })
    }

    fn formatting_text(
        self,
        id: Id,
        offset: CharOffset,
        from: &[MarkRun],
        to: &[MarkRun],
    ) -> Result<Self, ApplyError> {
        self.editing_text(id, |text| {
            let length = from
                .iter()
                .try_fold(0u32, |sum, run| sum.checked_add(run.length))
                .ok_or(ApplyError::OffsetOutOfRange)?;
            let end = end_of(offset, length)?;
            let found = text
                .slice(offset, end)
                .ok_or(ApplyError::OffsetOutOfRange)?;
            let (from, to) = (canonical(from), canonical(to));
            if found.runs() != from {
                return Err(ApplyError::ContentMismatch);
            }
            if from == to {
                return Err(ApplyError::EmptyOperation);
            }
            let formatted = Text::from_runs(found.as_str(), to)
                .filter(Text::objects_sit_on_their_character)
                .ok_or(ApplyError::InvalidStructure)?;
            text.replaced(offset, end, &formatted)
                .ok_or(ApplyError::OffsetOutOfRange)
        })
    }

    fn inserting_node(mut self, after: Option<Id>, node: &Arc<Node>) -> Result<Self, ApplyError> {
        if self.node(node.id).is_some() {
            return Err(ApplyError::NodeAlreadyExists);
        }
        let depth = self.depth_inside(node.parent)?;
        let is_acceptable = node.id != Id::NIL
            && node.children().is_empty()
            && node.is_consistent()
            && depth.has_room_for(node);
        if !is_acceptable {
            return Err(ApplyError::InvalidStructure);
        }
        let place = Place {
            parent: node.parent,
            after,
        };
        self = self.with_child(place, node)?;
        self.nodes.insert_mut(node.id, Arc::clone(node));
        Ok(self)
    }

    fn removing_node(mut self, after: Option<Id>, node: &Arc<Node>) -> Result<Self, ApplyError> {
        let existing = self.node(node.id).ok_or(ApplyError::NodeNotFound)?;
        let place = Place {
            parent: node.parent,
            after,
        };
        if existing != node || self.place_of(node.id) != Some(place) {
            return Err(ApplyError::ContentMismatch);
        }
        if !node.children().is_empty() {
            return Err(ApplyError::InvalidStructure);
        }
        self = self.without_child(place.parent, node.id);
        self.nodes.remove_mut(&node.id);
        Ok(self)
    }

    fn moving_node(self, id: Id, from: Place, to: Place) -> Result<Self, ApplyError> {
        let node = Arc::clone(self.node(id).ok_or(ApplyError::NodeNotFound)?);
        if self.place_of(id) != Some(from) {
            return Err(ApplyError::ContentMismatch);
        }
        if from == to {
            return Err(ApplyError::EmptyOperation);
        }
        let depth = self.depth_inside(to.parent)?;
        let enters_itself = to
            .parent
            .is_some_and(|parent| parent == id || self.is_within(parent, id));
        if enters_itself || !self.has_room_for_all_of(&node, depth) {
            return Err(ApplyError::InvalidStructure);
        }
        self.without_child(from.parent, id)
            .with_child(to, &node)?
            .editing(id, |node| {
                node.parent = to.parent;
                Ok(())
            })
    }

    fn setting_detail(
        mut self,
        name: &str,
        from: Option<&Value>,
        to: Option<&Value>,
    ) -> Result<Self, ApplyError> {
        check_name(name)?;
        check_change(self.details.get(name), from, to)?;
        let is_readable =
            name.len() <= MAX_DETAIL_NAME && !name.chars().any(|character| character < ' ');
        let is_meaningful = to
            .and_then(Value::as_str)
            .is_none_or(|text| !text.is_empty() && text.len() <= MAX_DETAIL_VALUE);
        if to.is_some() && !(is_readable && is_meaningful) {
            return Err(ApplyError::InvalidStructure);
        }
        self.details = self.details.with(name, to.cloned());
        Ok(self)
    }

    fn inserting_annotation(mut self, new: &Arc<Annotation>) -> Result<Self, ApplyError> {
        if self.annotation(new.id).is_some() {
            return Err(ApplyError::NodeAlreadyExists);
        }
        if !new.is_valid() {
            return Err(ApplyError::InvalidStructure);
        }
        self.annotations.insert_mut(new.id, Arc::clone(new));
        Ok(self)
    }

    fn removing_annotation(mut self, old: &Arc<Annotation>) -> Result<Self, ApplyError> {
        self.check_annotation(old)?;
        self.annotations.remove_mut(&old.id);
        Ok(self)
    }

    fn changing_annotation(
        mut self,
        from: &Arc<Annotation>,
        to: &Arc<Annotation>,
    ) -> Result<Self, ApplyError> {
        if from == to {
            return Err(ApplyError::EmptyOperation);
        }
        if from.id != to.id || !to.is_valid() {
            return Err(ApplyError::InvalidStructure);
        }
        self.check_annotation(from)?;
        self.annotations.insert_mut(to.id, Arc::clone(to));
        Ok(self)
    }

    fn check_annotation(&self, expected: &Arc<Annotation>) -> Result<(), ApplyError> {
        match self.annotation(expected.id) {
            None => Err(ApplyError::NodeNotFound),
            Some(existing) if existing != expected => Err(ApplyError::ContentMismatch),
            Some(_) => Ok(()),
        }
    }

    fn with_child(self, place: Place, child: &Node) -> Result<Self, ApplyError> {
        let parent = match place.parent {
            Some(parent) => Some(&**self.node(parent).ok_or(ApplyError::NodeNotFound)?),
            None => None,
        };
        if !may_hold(parent, &child.kind) {
            return Err(ApplyError::InvalidStructure);
        }
        let siblings = self.siblings(place.parent);
        let index = match place.after {
            None => 0,
            Some(after) => {
                self.node(after).ok_or(ApplyError::NodeNotFound)?;
                let found = siblings.iter().position(|sibling| *sibling == after);
                found.ok_or(ApplyError::InvalidStructure)? + 1
            }
        };
        let (before, following) = siblings.split_at(index);
        let follows_notes = before
            .last()
            .and_then(|id| self.node(*id))
            .is_some_and(|node| node.kind == NodeKind::Notes);
        let notes_would_not_be_last = child.kind == NodeKind::Notes && !following.is_empty();
        if follows_notes || notes_would_not_be_last {
            return Err(ApplyError::InvalidStructure);
        }
        let children = [before, &[child.id], following].concat();
        Ok(self.with_children(place.parent, children.into()))
    }

    fn without_child(self, parent: Option<Id>, child: Id) -> Self {
        let siblings = self.siblings(parent).iter().copied();
        let children = siblings.filter(|sibling| *sibling != child).collect();
        self.with_children(parent, children)
    }

    fn with_children(mut self, parent: Option<Id>, children: Arc<[Id]>) -> Self {
        self.order = Arc::default();
        let Some(id) = parent else {
            self.roots = children;
            return self;
        };
        if let Some(node) = self.node(id) {
            let changed = Node {
                content: Content::Children(children),
                ..Node::clone(node)
            };
            self.nodes.insert_mut(id, Arc::new(changed));
        }
        self
    }

    fn depth_inside(&self, parent: Option<Id>) -> Result<Depth, ApplyError> {
        let Some(id) = parent else {
            return Ok(Depth::default());
        };
        let node = self.node(id).ok_or(ApplyError::NodeNotFound)?;
        Ok(self
            .ancestors(id)
            .chain([node])
            .fold(Depth::default(), |depth, node| depth.inside(node)))
    }

    fn has_room_for_all_of(&self, node: &Node, depth: Depth) -> bool {
        let mut open = vec![(node, depth)];
        while let Some((node, depth)) = open.pop() {
            if !depth.has_room_for(node) {
                return false;
            }
            let children = node.children().iter().filter_map(|id| self.node(*id));
            open.extend(children.map(|child| (&**child, depth.inside(node))));
        }
        true
    }

    fn check_what_was_touched(&self, operations: &[Operation]) -> Result<(), ApplyError> {
        let mut changes_the_tree = false;
        for operation in operations {
            let touched = match operation {
                Operation::InsertNode { node, .. } => Some(node.id),
                Operation::RemoveNode { node, .. } => node.parent,
                Operation::MoveNode { from_parent, .. } => *from_parent,
                _ => continue,
            };
            changes_the_tree = true;
            if let Some(node) = touched.and_then(|id| self.node(id)) {
                self.check_that_it_is_filled(node)
                    .map_err(|_| ApplyError::InvalidStructure)?;
            }
        }
        if changes_the_tree {
            self.check_that_a_body_exists()
                .map_err(|_| ApplyError::InvalidStructure)?;
        }
        Ok(())
    }
}

fn exchange<T: Clone + PartialEq>(current: &mut T, from: &T, to: &T) -> Result<(), ApplyError> {
    check_change(Some(&*current), Some(from), Some(to))?;
    *current = to.clone();
    Ok(())
}

fn check_change<T: PartialEq>(
    current: Option<&T>,
    from: Option<&T>,
    to: Option<&T>,
) -> Result<(), ApplyError> {
    if current != from {
        return Err(ApplyError::ContentMismatch);
    }
    if from == to {
        return Err(ApplyError::EmptyOperation);
    }
    Ok(())
}

fn check_name(name: &str) -> Result<(), ApplyError> {
    if name.is_empty() {
        return Err(ApplyError::InvalidStructure);
    }
    Ok(())
}

fn end_of(offset: CharOffset, length: u32) -> Result<CharOffset, ApplyError> {
    if length == 0 {
        return Err(ApplyError::EmptyOperation);
    }
    offset
        .0
        .checked_add(length)
        .map(CharOffset)
        .ok_or(ApplyError::OffsetOutOfRange)
}

fn canonical(runs: &[MarkRun]) -> Vec<MarkRun> {
    merged(runs.iter().cloned())
}
