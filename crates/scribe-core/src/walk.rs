use crate::{
    CharOffset, Document, Id, LINE_BREAK, Node, NodeKind, OBJECT_CHARACTER, Position, Selection,
};
use std::cmp::Ordering;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub parent: Option<Id>,
    pub after: Option<Id>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub node: Id,
    pub from: CharOffset,
    pub to: CharOffset,
}

impl Span {
    pub fn is_empty(&self) -> bool {
        self.from >= self.to
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Direction {
    Forward,
    Backward,
}

#[derive(Clone, Debug)]
pub struct Blocks<'a> {
    document: &'a Document,
    open: Vec<&'a [Id]>,
    direction: Direction,
}

impl<'a> Iterator for Blocks<'a> {
    type Item = &'a Arc<Node>;

    fn next(&mut self) -> Option<Self::Item> {
        while let Some(siblings) = self.open.pop() {
            let step = match self.direction {
                Direction::Forward => siblings.split_first(),
                Direction::Backward => siblings.split_last(),
            };
            let Some((id, rest)) = step else {
                continue;
            };
            self.open.push(rest);
            let Some(node) = self.document.node(*id) else {
                continue;
            };
            if !node.is_container() {
                return Some(node);
            }
            self.open.push(node.children());
        }
        None
    }
}

impl Document {
    pub fn blocks(&self) -> Blocks<'_> {
        self.blocks_in(self.roots(), Direction::Forward)
    }

    pub fn blocks_within(&self, id: Id) -> Blocks<'_> {
        self.blocks_in(self.as_slice(id), Direction::Forward)
    }

    pub fn blocks_after(&self, id: Id) -> Blocks<'_> {
        self.blocks_beside(id, Direction::Forward)
    }

    pub fn blocks_before(&self, id: Id) -> Blocks<'_> {
        self.blocks_beside(id, Direction::Backward)
    }

    pub fn body_blocks(&self) -> Blocks<'_> {
        self.blocks_in(self.body_roots(), Direction::Forward)
    }

    pub fn last_body_block(&self) -> Option<&Arc<Node>> {
        self.blocks_in(self.body_roots(), Direction::Backward)
            .next()
    }

    pub fn notes(&self) -> Option<&Arc<Node>> {
        self.node(*self.roots().last()?)
            .filter(|node| node.kind == NodeKind::Notes)
    }

    pub(crate) fn body_roots(&self) -> &[Id] {
        match (self.notes(), self.roots().split_last()) {
            (Some(_), Some((_, body))) => body,
            _ => self.roots(),
        }
    }

    pub fn paragraphs(&self) -> impl Iterator<Item = &Arc<Node>> {
        self.blocks().filter(|node| node.text().is_some())
    }

    pub fn first_block(&self) -> Option<&Arc<Node>> {
        self.blocks().next()
    }

    pub fn last_block(&self) -> Option<&Arc<Node>> {
        self.blocks_in(self.roots(), Direction::Backward).next()
    }

    pub fn first_block_within(&self, id: Id) -> Option<&Arc<Node>> {
        self.blocks_within(id).next()
    }

    pub fn last_block_within(&self, id: Id) -> Option<&Arc<Node>> {
        self.blocks_in(self.as_slice(id), Direction::Backward)
            .next()
    }

    pub fn next_block(&self, id: Id) -> Option<&Arc<Node>> {
        self.blocks_after(id).next()
    }

    pub fn previous_block(&self, id: Id) -> Option<&Arc<Node>> {
        self.blocks_before(id).next()
    }

    pub fn next_paragraph(&self, id: Id) -> Option<&Arc<Node>> {
        self.blocks_after(id).find(|node| node.text().is_some())
    }

    pub fn previous_paragraph(&self, id: Id) -> Option<&Arc<Node>> {
        self.blocks_before(id).find(|node| node.text().is_some())
    }

    pub fn ancestors(&self, id: Id) -> impl Iterator<Item = &Arc<Node>> {
        let parent_of = |node: &Arc<Node>| node.parent.and_then(|parent| self.node(parent));
        std::iter::successors(self.node(id).and_then(parent_of), move |node| {
            parent_of(node)
        })
    }

    pub fn path(&self, id: Id) -> Vec<Id> {
        let mut path: Vec<Id> = self
            .node(id)
            .into_iter()
            .chain(self.ancestors(id))
            .map(|node| node.id)
            .collect();
        path.reverse();
        path
    }

    pub fn is_within(&self, id: Id, container: Id) -> bool {
        self.ancestors(id).any(|node| node.id == container)
    }

    pub fn footnote_holding(&self, id: Id) -> Option<Id> {
        self.ancestors(id)
            .find(|node| node.kind == NodeKind::Footnote)
            .map(|node| node.id)
    }

    pub fn index_in_parent(&self, id: Id) -> Option<usize> {
        self.siblings(self.node(id)?.parent)
            .iter()
            .position(|sibling| *sibling == id)
    }

    pub fn place_of(&self, id: Id) -> Option<Place> {
        let parent = self.node(id)?.parent;
        let index = self.index_in_parent(id)?;
        let after = index
            .checked_sub(1)
            .and_then(|index| self.siblings(parent).get(index))
            .copied();
        Some(Place { parent, after })
    }

    pub fn holds_position(&self, position: Position) -> bool {
        self.node(position.node)
            .is_some_and(|node| !node.is_container() && position.offset.0 <= node.text_length())
    }

    pub fn holds_selection(&self, selection: Selection) -> bool {
        self.holds_position(selection.anchor) && self.holds_position(selection.caret)
    }

    pub fn compare_nodes(&self, one: Id, other: Id) -> Option<Ordering> {
        if one == other {
            return self.node(one).map(|_| Ordering::Equal);
        }
        let known = self
            .order
            .get()
            .and_then(|order| Some((order.index_of(one)?, order.index_of(other)?)));
        if let Some((one, other)) = known {
            return Some(one.cmp(&other));
        }
        let (one, other) = (self.path(one), self.path(other));
        if one.is_empty() || other.is_empty() {
            return None;
        }
        let shared = one.iter().zip(&other).take_while(|(a, b)| a == b).count();
        let (Some(a), Some(b)) = (one.get(shared), other.get(shared)) else {
            return Some(one.len().cmp(&other.len()));
        };
        Some(self.index_in_parent(*a)?.cmp(&self.index_in_parent(*b)?))
    }

    pub fn compare_positions(&self, one: Position, other: Position) -> Option<Ordering> {
        self.compare_nodes(one.node, other.node)
            .map(|order| order.then(one.offset.cmp(&other.offset)))
    }

    pub fn ordered(&self, selection: Selection) -> (Position, Position) {
        match self.compare_positions(selection.anchor, selection.caret) {
            Some(Ordering::Greater) => (selection.caret, selection.anchor),
            _ => (selection.anchor, selection.caret),
        }
    }

    pub fn blocks_between(&self, first: Id, last: Id) -> impl Iterator<Item = &Arc<Node>> {
        let mut reached_the_last = false;
        self.node(first)
            .into_iter()
            .chain(self.blocks_after(first))
            .take_while(move |node| {
                let is_included = !reached_the_last;
                reached_the_last |= node.id == last;
                is_included
            })
    }

    pub fn selected_spans(&self, selection: Selection) -> Vec<Span> {
        if !self.holds_selection(selection) {
            return Vec::new();
        }
        let cells = self.selected_cells(selection);
        if !cells.is_empty() {
            return cells
                .iter()
                .flat_map(|cell| self.blocks_within(cell.id))
                .map(|node| Span {
                    node: node.id,
                    from: CharOffset(0),
                    to: CharOffset(node.text_length()),
                })
                .collect();
        }
        let (start, end) = self.ordered(selection);
        self.blocks_between(start.node, end.node)
            .map(|node| Span {
                node: node.id,
                from: if node.id == start.node {
                    start.offset
                } else {
                    CharOffset(0)
                },
                to: if node.id == end.node {
                    end.offset
                } else {
                    CharOffset(node.text_length())
                },
            })
            .collect()
    }

    pub fn selected_text(&self, selection: Selection) -> String {
        let lines: Vec<String> = self
            .selected_spans(selection)
            .into_iter()
            .filter_map(|span| {
                let text = self.node(span.node)?.text()?.slice(span.from, span.to)?;
                Some(readable(text.as_str()))
            })
            .collect();
        lines.join("\n")
    }

    fn as_slice(&self, id: Id) -> &[Id] {
        self.node(id)
            .map_or(&[], |node| std::slice::from_ref(&node.id))
    }

    fn blocks_in<'a>(&'a self, nodes: &'a [Id], direction: Direction) -> Blocks<'a> {
        Blocks {
            document: self,
            open: vec![nodes],
            direction,
        }
    }

    fn blocks_beside(&self, id: Id, direction: Direction) -> Blocks<'_> {
        let mut open = Vec::new();
        for id in self.path(id) {
            let siblings = self
                .node(id)
                .map_or(&[][..], |node| self.siblings(node.parent));
            let Some(index) = siblings.iter().position(|sibling| *sibling == id) else {
                continue;
            };
            open.push(match direction {
                Direction::Forward => &siblings[index + 1..],
                Direction::Backward => &siblings[..index],
            });
        }
        Blocks {
            document: self,
            open,
            direction,
        }
    }
}

fn readable(text: &str) -> String {
    text.chars()
        .filter(|character| *character != OBJECT_CHARACTER)
        .map(|character| match character {
            LINE_BREAK => '\n',
            other => other,
        })
        .collect()
}
