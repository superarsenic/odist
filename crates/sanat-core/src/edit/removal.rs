use crate::{Content, Document, Id, Node, NodeKind, Operation};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub(super) struct Removal {
    pub(super) removed: Vec<Id>,
    pub(super) cleared: Vec<Id>,
    pub(super) containers: Vec<Id>,
}

impl Removal {
    pub(super) fn of(document: &Document, blocks: &[Id]) -> Self {
        let inside: HashSet<Id> = blocks.iter().copied().collect();
        let mut result = Self {
            removed: Vec::new(),
            cleared: Vec::new(),
            containers: Vec::new(),
        };
        let mut kept_in: HashMap<Id, Option<Id>> = HashMap::new();
        for id in blocks.iter().copied() {
            let holds_it = |container: &Id| document.is_within(id, *container);
            if result.containers.last().is_some_and(holds_it) {
                continue;
            }
            if let Some(container) = outermost_covered(document, id, &inside) {
                result.containers.push(container);
                continue;
            }
            let parent = document.node(id).and_then(|node| node.parent);
            let kept = parent.and_then(|parent| {
                *kept_in
                    .entry(parent)
                    .or_insert_with(|| first_if_all_are_covered(document, parent, &inside))
            });
            if kept == Some(id) {
                result.cleared.push(id);
            } else {
                result.removed.push(id);
            }
        }
        result
    }
}

fn outermost_covered(document: &Document, id: Id, inside: &HashSet<Id>) -> Option<Id> {
    let is_covered = |container: &Arc<Node>| {
        let first = document.first_block_within(container.id);
        let last = document.last_block_within(container.id);
        [first, last]
            .into_iter()
            .all(|block| block.is_some_and(|block| inside.contains(&block.id)))
    };
    document
        .ancestors(id)
        .filter(|node| node.kind == NodeKind::Table || is_block_group(node))
        .filter(|node| is_covered(node))
        .last()
        .map(|node| node.id)
}

fn first_if_all_are_covered(document: &Document, parent: Id, inside: &HashSet<Id>) -> Option<Id> {
    let mut blocks = document
        .siblings(Some(parent))
        .iter()
        .filter(|id| document.node(**id).is_some_and(|node| !node.is_container()));
    let first = blocks.next()?;
    (inside.contains(first) && blocks.all(|id| inside.contains(id))).then_some(*first)
}

pub(super) fn is_block_group(node: &Node) -> bool {
    node.is_container() && (node.kind == NodeKind::Callout || node.is_unknown())
}

pub(super) fn would_be_unfilled(document: &Document, holder: &Node, removed: &Node) -> bool {
    let mut others = holder
        .children()
        .iter()
        .filter(|id| **id != removed.id)
        .filter_map(|id| document.node(*id));
    if holder.kind == NodeKind::Cell {
        !others.any(|node| node.kind != NodeKind::Table)
    } else {
        others.next().is_none()
    }
}

pub(super) fn removing_with_children(
    document: &Document,
    node: &Arc<Node>,
    after: Option<Id>,
) -> Vec<Operation> {
    let mut operations = Vec::new();
    collect_removals(document, node, after, &mut operations);
    operations
}

fn collect_removals(
    document: &Document,
    node: &Arc<Node>,
    after: Option<Id>,
    operations: &mut Vec<Operation>,
) {
    let children = node.children();
    for (index, id) in children.iter().enumerate().rev() {
        if let Some(child) = document.node(*id) {
            let before = index.checked_sub(1).and_then(|index| children.get(index));
            collect_removals(document, child, before.copied(), operations);
        }
    }
    let emptied = if children.is_empty() {
        Arc::clone(node)
    } else {
        Arc::new(Node {
            content: Content::Children(Arc::default()),
            ..Node::clone(node)
        })
    };
    operations.push(Operation::RemoveNode {
        after,
        node: emptied,
    });
}
