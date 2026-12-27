use super::removal::{Removal, removing_with_children, would_be_unfilled};
use super::tracking::Writer;
use crate::structure::Depth;
use crate::table::places_fit;
use crate::text::merged;
use crate::{
    AnnotationSet, Attributes, CharOffset, Content, Document, Id, MarkRun, Marks, Node, NodeKind,
    Operation, Place, Position, Selection, StyleRef, Table, Text, Transaction, UndoGrouping,
    attribute,
};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;

pub(super) struct Builder {
    document: Document,
    operations: Vec<Operation>,
    selection: Selection,
    has_failed: bool,
    cells_brought: usize,
    pub(super) writer: Option<Writer>,
}

impl Builder {
    pub(super) fn new(document: &Document, selection: Selection) -> Self {
        Self {
            document: document.clone(),
            operations: Vec::new(),
            selection,
            has_failed: false,
            cells_brought: 0,
            writer: None,
        }
    }

    pub(super) fn continuing(document: Document, operations: Vec<Operation>) -> Self {
        Self {
            document,
            operations,
            selection: Selection::at(Position::new(Id::NIL, 0)),
            has_failed: false,
            cells_brought: 0,
            writer: None,
        }
    }

    pub(super) fn into_parts(self) -> Option<(Document, Vec<Operation>)> {
        (!self.has_failed).then_some((self.document, self.operations))
    }

    pub(super) fn operations(&self) -> &[Operation] {
        &self.operations
    }

    pub(super) fn changed_nodes(&self) -> impl Iterator<Item = Id> {
        self.operations
            .iter()
            .filter_map(|operation| match operation {
                Operation::InsertText { node, .. }
                | Operation::DeleteText { node, .. }
                | Operation::FormatText { node, .. }
                | Operation::SetNodeAnnotations { node, .. } => Some(*node),
                Operation::InsertNode { node, .. } => Some(node.id),
                _ => None,
            })
    }

    pub(super) fn bringing_cells(self, count: usize) -> Self {
        Self {
            cells_brought: count,
            ..self
        }
    }

    pub(super) fn may_fill(&mut self, table: &Table, rows: usize, columns: usize) -> bool {
        let cells = table.cells().len() + self.cells_brought;
        self.has_failed |= !places_fit(rows, columns, cells);
        !self.has_failed
    }

    pub(super) fn document(&self) -> &Document {
        &self.document
    }

    pub(super) fn push(&mut self, operation: Operation) {
        self.push_all(vec![operation]);
    }

    pub(super) fn push_all(&mut self, operations: Vec<Operation>) {
        if self.has_failed {
            return;
        }
        match self.document.performing_all(&operations) {
            Ok(changed) => {
                self.document = changed;
                self.operations.extend(operations);
            }
            Err(error) => {
                debug_assert!(false, "{error}: {operations:?}");
                self.has_failed = true;
            }
        }
    }

    pub(super) fn finish(self, grouping: UndoGrouping, caret: Position) -> Transaction {
        self.selecting(grouping, Selection::at(caret))
    }

    pub(super) fn finish_keeping_selection(self) -> Transaction {
        let selection = self.selection;
        self.selecting(UndoGrouping::Separate, selection)
    }

    fn selecting(self, grouping: UndoGrouping, after: Selection) -> Transaction {
        let (operations, after) = if self.has_failed {
            (Vec::new(), self.selection)
        } else {
            (self.operations, after)
        };
        Transaction {
            grouping,
            selection_before: Some(self.selection),
            selection_after: Some(after),
            ..Transaction::new(operations)
        }
    }

    pub(super) fn node(&self, id: Id) -> Option<Arc<Node>> {
        self.document.node(id).cloned()
    }

    pub(super) fn insert_text(&mut self, at: Position, text: Text) {
        if !text.is_empty() {
            self.push(Operation::InsertText {
                node: at.node,
                offset: at.offset,
                text,
            });
        }
    }

    pub(super) fn cut(&mut self, node: Id, from: CharOffset, to: CharOffset) {
        let covered = self
            .node(node)
            .and_then(|node| node.text()?.slice(from, to))
            .filter(|text| !text.is_empty());
        if let Some(text) = covered {
            self.push(Operation::DeleteText {
                node,
                offset: from,
                text,
            });
        }
    }

    pub(super) fn change_marks(
        &mut self,
        node: Id,
        from: CharOffset,
        to: CharOffset,
        change: impl Fn(&Marks) -> Marks,
    ) {
        let before = self
            .node(node)
            .and_then(|node| Some(node.text()?.runs_between(from, to)))
            .unwrap_or_default();
        let after = merged(before.iter().map(|run| MarkRun {
            length: run.length,
            marks: change(&run.marks),
        }));
        if after != before {
            self.push(Operation::FormatText {
                node,
                offset: from,
                from: before.into(),
                to: after.into(),
            });
        }
    }

    pub(super) fn insert_nodes(&mut self, mut after: Option<Id>, nodes: Vec<Node>) {
        let operations = nodes
            .into_iter()
            .map(|node| Operation::InsertNode {
                after: after.replace(node.id),
                node: Arc::new(node),
            })
            .collect();
        self.push_all(operations);
    }

    pub(super) fn remove_node(&mut self, id: Id) {
        if let (Some(node), Some(place)) = (self.node(id), self.document.place_of(id)) {
            self.push(Operation::RemoveNode {
                after: place.after,
                node,
            });
        }
    }

    fn remove_blocks(&mut self, blocks: &[Id]) {
        let mut predecessors: HashMap<Option<Id>, HashMap<Id, Id>> = HashMap::new();
        let mut operations = Vec::with_capacity(blocks.len());
        for id in blocks.iter().rev() {
            let Some(node) = self.node(*id) else {
                continue;
            };
            let known = predecessors.entry(node.parent).or_insert_with(|| {
                let siblings = self.document.siblings(node.parent);
                let following = siblings.iter().skip(1).copied();
                following.zip(siblings.iter().copied()).collect()
            });
            operations.push(Operation::RemoveNode {
                after: known.get(id).copied(),
                node,
            });
        }
        self.push_all(operations);
    }

    pub(super) fn move_node(&mut self, id: Id, to: Place) {
        if let Some(from) = self.document.place_of(id).filter(|from| *from != to) {
            self.push(Operation::MoveNode {
                node: id,
                from_parent: from.parent,
                from_after: from.after,
                to_parent: to.parent,
                to_after: to.after,
            });
        }
    }

    pub(super) fn set_style(&mut self, id: Id, style: StyleRef) {
        if let Some(node) = self.node(id).filter(|node| node.style != style) {
            self.push(Operation::SetStyle {
                node: id,
                from: node.style,
                to: style,
            });
        }
    }

    pub(super) fn set_attribute(&mut self, id: Id, name: &str, value: Option<Value>) {
        let Some(node) = self.node(id) else {
            return;
        };
        let before = node.attributes.get(name);
        if before != value.as_ref() {
            self.push(Operation::SetAttribute {
                node: id,
                name: name.into(),
                from: before.cloned(),
                to: value,
            });
        }
    }

    pub(super) fn set_detail(&mut self, name: &str, value: Option<Value>) {
        let before = self.document.details().get(name).cloned();
        if before != value {
            self.push(Operation::SetDetail {
                name: name.into(),
                from: before,
                to: value,
            });
        }
    }

    pub(super) fn remove_tree(&mut self, id: Id) {
        if let (Some(node), Some(place)) = (self.node(id), self.document.place_of(id)) {
            self.push_all(removing_with_children(&self.document, &node, place.after));
        }
    }

    pub(super) fn remove_children(&mut self, parent: Option<Id>) {
        let siblings = self.document.siblings(parent);
        let mut operations = Vec::new();
        for (index, child) in siblings.iter().enumerate().rev() {
            if let Some(child) = self.document.node(*child) {
                let before = index.checked_sub(1).and_then(|index| siblings.get(index));
                let removals = removing_with_children(&self.document, child, before.copied());
                operations.extend(removals);
            }
        }
        self.push_all(operations);
    }

    pub(super) fn set_annotations(&mut self, id: Id, annotations: AnnotationSet) {
        let changes = |node: &Arc<Node>| node.annotations != annotations;
        if let Some(node) = self.node(id).filter(changes) {
            self.push(Operation::SetNodeAnnotations {
                node: id,
                from: node.annotations.clone(),
                to: annotations,
            });
        }
    }

    pub(super) fn add_annotations(&mut self, id: Id, added: &AnnotationSet) {
        if let Some(node) = self.node(id) {
            self.set_annotations(id, node.annotations.united_with(added));
        }
    }

    pub(super) fn delete_selected(&mut self) -> Position {
        let cells = self.document.selected_cells(self.selection);
        let Some(front) = cells.first().map(|cell| cell.id) else {
            let (start, end) = self.document.ordered(self.selection);
            return self.delete_range(start, end);
        };
        for cell in &cells {
            let held = self.document.blocks_within(cell.id);
            let blocks: Vec<Id> = held.map(|node| node.id).collect();
            if self.writer.is_some() {
                self.erase_cell(&blocks);
            } else {
                self.remove_whole(&blocks);
            }
        }
        self.document
            .first_block_within(front)
            .map_or(self.selection.caret, |node| Position::new(node.id, 0))
    }

    pub(super) fn replace_selected(&mut self) -> Position {
        let (start, end) = self.document.ordered(self.selection);
        let length = |builder: &Self| {
            builder
                .node(start.node)
                .map_or(0, |node| node.text_length())
        };
        let before = length(self);
        let caret = self.delete_selected();
        if self.writer.is_none() || start.node != end.node || caret != start {
            return caret;
        }
        let removed = before - length(self);
        Position::new(end.node, end.offset.0 - removed)
    }

    fn erase_cell(&mut self, blocks: &[Id]) {
        for id in blocks {
            let Some(node) = self.node(*id) else {
                continue;
            };
            if node.text().is_some() {
                self.erase(node.id, CharOffset(0), CharOffset(node.text_length()));
            } else {
                self.erase_block(node.id);
            }
        }
    }

    pub(super) fn delete_range(&mut self, start: Position, end: Position) -> Position {
        if start.node == end.node {
            self.erase(start.node, start.offset, end.offset);
            return start;
        }
        let (Some(first), Some(last)) = (self.node(start.node), self.node(end.node)) else {
            return start;
        };
        let length = CharOffset(first.text_length());
        self.erase(first.id, start.offset, length);
        let between: Vec<Id> = self
            .document
            .blocks_after(first.id)
            .map(|node| node.id)
            .take_while(|id| *id != last.id)
            .collect();
        self.erase_blocks(&between);
        if self.writer.is_some() {
            self.erase(last.id, CharOffset(0), end.offset);
            if may_join(&first, &last) {
                self.erase_break_before(last.id);
            }
        } else if may_join(&first, &last) {
            self.append_and_remove(&last, end.offset, start);
        } else {
            self.cut(last.id, CharOffset(0), end.offset);
        }
        start
    }

    pub(super) fn merge(&mut self, into: Id, node: &Node) -> Position {
        let length = self.node(into).map_or(0, |node| node.text_length());
        let end = Position::new(into, length);
        self.append_and_remove(node, CharOffset(0), end);
        end
    }

    fn append_and_remove(&mut self, node: &Node, from: CharOffset, to: Position) {
        let tail = text_after(node, from);
        self.remove_node(node.id);
        if !tail.is_empty() {
            self.insert_text(to, tail);
            self.add_annotations(to.node, &node.annotations.ranges());
        }
    }

    pub(super) fn split(
        &mut self,
        at: Position,
        is_followed_by_body: &dyn Fn(StyleRef) -> bool,
    ) -> Position {
        let Some(node) = self.node(at.node) else {
            return at;
        };
        let tail = text_after(&node, at.offset);
        self.cut(node.id, at.offset, CharOffset(node.text_length()));
        let splits_text = !tail.is_empty();
        let mut following = Node::paragraph(tail).inside(node.parent);
        if splits_text || !is_followed_by_body(node.style) {
            following.style = node.style;
            following.attributes = attributes_of_the_next_paragraph(&node);
        }
        if splits_text {
            following.annotations = node.annotations.ranges();
        }
        let caret = Position::new(following.id, 0);
        self.insert_nodes(Some(node.id), vec![following]);
        self.mark_break_as_new(caret.node, at);
        caret
    }

    pub(super) fn beside_a_leaf(&mut self, caret: Position) -> Position {
        let stands_on_a_leaf = self
            .node(caret.node)
            .is_some_and(|node| matches!(node.content, Content::Leaf));
        if stands_on_a_leaf {
            self.split(caret, &|_| true)
        } else {
            caret
        }
    }

    pub(super) fn adopt_look(&mut self, id: Id, source: &Node) {
        let stands_in_the_flow = self.node(id).is_some_and(|node| node.parent.is_none());
        self.set_style(id, source.style);
        for name in layout_attributes().filter(|name| *name != attribute::BREAK) {
            self.set_attribute(id, name, source.attributes.get(name).cloned());
        }
        self.add_annotations(id, &source.annotations.ranges());
        let own_break = source.attributes.get(attribute::BREAK).cloned();
        if stands_in_the_flow && own_break.is_some() {
            self.set_attribute(id, attribute::BREAK, own_break);
        }
    }

    pub(super) fn notes_or_new(&mut self) -> Id {
        if let Some(notes) = self.document.notes() {
            return notes.id;
        }
        let notes = Node::container(NodeKind::Notes);
        let id = notes.id;
        let last = self.document.roots().last().copied();
        self.insert_nodes(last, vec![notes]);
        id
    }

    pub(super) fn clear(&mut self, id: Id) {
        let Some(node) = self.node(id) else {
            return;
        };
        if node.kind != NodeKind::Paragraph {
            self.insert_nodes(Some(id), vec![empty_paragraph(node.parent)]);
            self.remove_node(id);
            return;
        }
        self.cut(id, CharOffset(0), CharOffset(node.text_length()));
        self.set_style(id, plain_style(&self.document, &node));
        for name in layout_attributes() {
            self.set_attribute(id, name, None);
        }
        self.set_annotations(id, AnnotationSet::default());
    }

    pub(super) fn remove_whole(&mut self, blocks: &[Id]) {
        let removal = Removal::of(&self.document, blocks);
        self.remove_blocks(&removal.removed);
        for id in removal.cleared {
            self.clear(id);
        }
        for id in removal.containers {
            self.remove_container(id);
        }
    }

    pub(super) fn remove_container(&mut self, id: Id) {
        let (Some(node), Some(place)) = (self.node(id), self.document.place_of(id)) else {
            return;
        };
        let holder = place.parent.and_then(|parent| self.node(parent));
        let mut after = place.after;
        if holder.is_some_and(|holder| would_be_unfilled(&self.document, &holder, &node)) {
            let filler = empty_paragraph(place.parent);
            let filler_id = filler.id;
            self.insert_nodes(after, vec![filler]);
            after = Some(filler_id);
        }
        self.push_all(removing_with_children(&self.document, &node, after));
    }

    pub(super) fn ensure_trailing_paragraph(&mut self) {
        let last = self
            .document
            .roots()
            .iter()
            .rev()
            .filter_map(|id| self.document.node(*id))
            .find(|node| node.kind != NodeKind::Notes);
        let stays_reachable =
            last.is_some_and(|node| !node.is_container() || node.kind == NodeKind::Callout);
        if !stays_reachable {
            let after = last.map(|node| node.id);
            self.insert_nodes(after, vec![empty_paragraph(None)]);
        }
    }
}

pub(super) fn empty_paragraph(parent: Option<Id>) -> Node {
    Node::paragraph(Text::default()).inside(parent)
}

fn text_after(node: &Node, offset: CharOffset) -> Text {
    node.text()
        .and_then(|text| text.slice(offset, text.len()))
        .unwrap_or_default()
}

pub(super) fn may_join(first: &Node, last: &Node) -> bool {
    first.parent == last.parent
        && first.kind == NodeKind::Paragraph
        && last.kind == NodeKind::Paragraph
}

pub(super) fn plain_style(document: &Document, node: &Node) -> StyleRef {
    let holder = node.parent.and_then(|parent| document.node(parent));
    if holder.is_some_and(|holder| holder.kind == NodeKind::Footnote) {
        StyleRef::Footnote
    } else {
        StyleRef::Body
    }
}

pub(super) fn may_hold_tree(
    document: &Document,
    parent: Option<Id>,
    source: &Document,
    root: Id,
) -> bool {
    let depth = document.depth_inside(parent);
    depth.is_ok_and(|depth| has_room_for_tree(depth, source, root))
}

pub(super) fn has_room_for_tree(depth: Depth, source: &Document, root: Id) -> bool {
    let mut open = vec![(root, depth)];
    while let Some((id, depth)) = open.pop() {
        let Some(node) = source.node(id) else {
            return false;
        };
        if !depth.has_room_for(node) {
            return false;
        }
        let within = depth.inside(node);
        open.extend(node.children().iter().map(|child| (*child, within)));
    }
    true
}

pub(super) fn known_attributes(node: &Node) -> Attributes {
    layout_attributes()
        .filter_map(|name| Some((name.to_owned(), node.attributes.get(name)?.clone())))
        .collect()
}

fn layout_attributes() -> impl Iterator<Item = &'static str> {
    attribute::PARAGRAPH_FORMAT.into_iter().chain([
        attribute::ALIGNMENT,
        attribute::COLUMNS,
        attribute::LIST,
        attribute::BREAK,
    ])
}

pub(super) fn attributes_of_the_next_paragraph(node: &Node) -> Attributes {
    let list = node.list().map(|item| {
        let following = item.following().to_attribute();
        (attribute::LIST.to_owned(), following)
    });
    layout_attributes()
        .filter(|name| !matches!(*name, attribute::LIST | attribute::BREAK))
        .filter(|name| *name != attribute::ALIGNMENT || node.kind == NodeKind::Paragraph)
        .filter_map(|name| Some((name.to_owned(), node.attributes.get(name)?.clone())))
        .chain(list)
        .collect()
}
