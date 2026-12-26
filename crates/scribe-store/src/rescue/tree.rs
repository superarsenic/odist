use super::rows::FoundNode;
use scribe_core::{Content, Id, MAX_CONTAINER_DEPTH, MAX_TABLE_DEPTH, Node, NodeKind, Text};
use std::collections::{HashMap, HashSet};

const LEVELS_OF_A_TABLE: usize = 3;

#[derive(Clone, Default)]
struct Outer {
    holder: Option<(Id, NodeKind)>,
    depth: usize,
    tables: usize,
}

impl Outer {
    fn within(&self, id: Id, kind: &NodeKind) -> Self {
        Self {
            holder: Some((id, kind.clone())),
            depth: self.depth + usize::from(*kind != NodeKind::Notes),
            tables: self.tables + usize::from(*kind == NodeKind::Table),
        }
    }

    fn may_hold(&self, node: &Node, is_container: bool) -> bool {
        let holder = self.holder.as_ref().map(|(_, kind)| kind);
        let holds_blocks = !matches!(
            holder,
            Some(NodeKind::Table | NodeKind::Row | NodeKind::Notes)
        );
        match node.kind {
            NodeKind::Row => holder == Some(&NodeKind::Table),
            NodeKind::Cell => holder == Some(&NodeKind::Row),
            NodeKind::Footnote => holder == Some(&NodeKind::Notes),
            NodeKind::Notes => false,
            NodeKind::Table => {
                holds_blocks
                    && self.tables < MAX_TABLE_DEPTH
                    && self.depth + LEVELS_OF_A_TABLE <= MAX_CONTAINER_DEPTH
            }
            _ => holds_blocks && self.depth + usize::from(is_container) <= MAX_CONTAINER_DEPTH,
        }
    }
}

struct Placing {
    order: Vec<Id>,
    left: HashMap<Id, Node>,
    children: HashMap<Id, Vec<Id>>,
    free_names: HashSet<Id>,
    placed: Vec<Node>,
    notes: Vec<Node>,
    is_incomplete: bool,
}

#[derive(Default)]
pub(super) struct Placed {
    pub(super) nodes: Vec<Node>,
    pub(super) moved: usize,
    pub(super) is_incomplete: bool,
}

fn blocks_among(nodes: &[Node]) -> usize {
    nodes.iter().filter(|node| !node.is_container()).count()
}

impl Placing {
    fn of(found: Vec<Node>) -> Self {
        let mut placing = Self {
            order: found.iter().map(|node| node.id).collect(),
            left: HashMap::new(),
            children: HashMap::new(),
            free_names: found.iter().filter_map(|node| node.parent).collect(),
            placed: Vec::new(),
            notes: Vec::new(),
            is_incomplete: false,
        };
        for node in found {
            placing.free_names.remove(&node.id);
            if let Some(parent) = node.parent {
                placing.children.entry(parent).or_default().push(node.id);
            }
            placing.left.insert(node.id, node);
        }
        placing.free_names.remove(&Id::NIL);
        placing
    }

    fn name_of_lost(&mut self, id: Option<Id>) -> Id {
        let name = id.filter(|id| self.free_names.remove(id));
        name.unwrap_or_else(Id::generate)
    }

    fn place(&mut self, id: Id, outer: &Outer) {
        let Some(node) = self.left.get(&id) else {
            return;
        };
        let has_children = self.children.contains_key(&id);
        let is_container = match (&node.content, &node.kind) {
            (Content::Text(_), _) => false,
            (_, kind) if kind.has_no_content() => false,
            (_, NodeKind::Unknown(_)) => has_children,
            _ => true,
        };
        if !outer.may_hold(node, is_container) {
            return;
        }
        let Some(mut node) = self.left.remove(&id) else {
            return;
        };
        node.parent = outer.holder.as_ref().map(|(id, _)| *id);
        if !is_container {
            self.placed.push(node);
            return;
        }
        let children = self.children.remove(&id).unwrap_or_default();
        node.content = Content::Children([].into());
        self.place_container(node, &children, outer);
    }

    fn place_container(&mut self, container: Node, children: &[Id], outer: &Outer) {
        let start = self.placed.len();
        let (id, kind) = (container.id, container.kind.clone());
        let within = outer.within(id, &kind);
        self.placed.push(container);
        for child in children {
            self.place(*child, &within);
        }
        let held = self.placed.iter().skip(start + 1);
        let mut held = held.filter(|node| node.parent == Some(id));
        let is_filled = match kind {
            NodeKind::Cell => held.any(|node| node.kind != NodeKind::Table),
            _ => held.next().is_some(),
        };
        if is_filled {
            return;
        }
        self.is_incomplete = true;
        if matches!(kind, NodeKind::Cell | NodeKind::Footnote) {
            let paragraph = Node::paragraph(Text::default());
            self.placed.push(paragraph.inside(id));
        } else {
            self.placed.truncate(start);
        }
    }

    fn siblings_like(&self, id: Id) -> Vec<Id> {
        let Some(node) = self.left.get(&id) else {
            return Vec::new();
        };
        let group = node.parent.and_then(|parent| self.children.get(&parent));
        let alike = |id: &&Id| {
            let sibling = self.left.get(id);
            sibling.is_some_and(|sibling| sibling.kind == node.kind)
        };
        group.map_or_else(
            || vec![id],
            |all| all.iter().filter(alike).copied().collect(),
        )
    }

    fn adopt(&mut self, id: Id, notes: Id) {
        let Some(node) = self.left.get(&id) else {
            return;
        };
        let (kind, parent) = (node.kind.clone(), node.parent);
        let top = Outer::default();
        match kind {
            NodeKind::Footnote => {
                std::mem::swap(&mut self.placed, &mut self.notes);
                self.place(id, &top.within(notes, &NodeKind::Notes));
                std::mem::swap(&mut self.placed, &mut self.notes);
            }
            NodeKind::Row => {
                let rows = self.siblings_like(id);
                let table = empty_container(NodeKind::Table, self.name_of_lost(parent));
                self.place_container(table, &rows, &top);
            }
            NodeKind::Cell => {
                let cells = self.siblings_like(id);
                let table = Node::container(NodeKind::Table);
                let within = top.within(table.id, &NodeKind::Table);
                let row =
                    empty_container(NodeKind::Row, self.name_of_lost(parent)).inside(table.id);
                self.placed.push(table);
                self.place_container(row, &cells, &within);
            }
            _ => self.place(id, &top),
        }
    }

    fn adopt_all(&mut self, notes: Id) {
        while !self.left.is_empty() {
            let count = self.left.len();
            for id in self.order.clone() {
                let parent = self.left.get(&id).map(|node| node.parent);
                let is_lost = parent.is_some_and(|parent| {
                    parent.is_none_or(|parent| !self.left.contains_key(&parent))
                });
                if is_lost {
                    self.adopt(id, notes);
                }
            }
            if self.left.len() == count {
                let next = self.order.iter().find(|id| self.left.contains_key(id));
                let Some(next) = next.copied() else {
                    return;
                };
                if let Some(node) = self.left.get_mut(&next) {
                    node.parent = None;
                }
            }
        }
    }
}

fn empty_container(kind: NodeKind, id: Id) -> Node {
    Node {
        id,
        ..Node::container(kind)
    }
}

pub(super) fn place(mut found: Vec<FoundNode>) -> Placed {
    found.sort_by(|one, other| (&one.position, one.node.id).cmp(&(&other.position, other.node.id)));
    let mut placing = Placing::of(found.into_iter().map(|found| found.node).collect());
    let is_of_kind = |placing: &Placing, id: &Id, kind: NodeKind| {
        let node = placing.left.get(id);
        node.is_some_and(|node| node.kind == kind)
    };
    let order = placing.order.clone();
    let mut notes = None;
    let mut footnotes = Vec::new();
    for id in &order {
        if !is_of_kind(&placing, id, NodeKind::Notes) {
            continue;
        }
        let inside = placing.children.remove(id).unwrap_or_default();
        let inside = inside.into_iter();
        footnotes.extend(inside.filter(|id| is_of_kind(&placing, id, NodeKind::Footnote)));
        let node = placing.left.remove(id);
        notes = notes.or(node);
    }
    let has_notes = notes.is_some();
    let mut notes = notes.unwrap_or_else(|| {
        let mut lost = order.iter().filter_map(|id| placing.left.get(id));
        let footnote = lost.find(|node| node.kind == NodeKind::Footnote);
        let parent = footnote.and_then(|footnote| footnote.parent);
        let id = placing.name_of_lost(parent);
        empty_container(NodeKind::Notes, id)
    });
    notes.parent = None;
    notes.content = Content::Children([].into());
    for id in &order {
        let node = placing.left.get(id);
        if node.is_some_and(|node| node.parent.is_none()) {
            placing.place(*id, &Outer::default());
        }
    }
    for id in footnotes {
        placing.adopt(id, notes.id);
    }
    let before = blocks_among(&placing.placed) + blocks_among(&placing.notes);
    placing.adopt_all(notes.id);
    let after = blocks_among(&placing.placed) + blocks_among(&placing.notes);
    let mut nodes = placing.placed;
    if !placing.notes.is_empty() {
        if nodes.is_empty() {
            placing.is_incomplete = true;
            nodes.push(Node::paragraph(Text::default()));
        }
        nodes.push(notes);
        nodes.append(&mut placing.notes);
    } else if has_notes {
        placing.is_incomplete = true;
    }
    Placed {
        nodes,
        moved: after.saturating_sub(before),
        is_incomplete: placing.is_incomplete,
    }
}
