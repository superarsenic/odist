use crate::ImportError;
use scribe_core::{Id, Node, NodeKind, StyleRef};
use std::collections::HashMap;

const MAX_COPIED_BYTES: usize = 64 * 1024 * 1024;

pub struct DefinedNote {
    pub label: String,
    pub id: Id,
    pub nodes: Vec<Node>,
}

pub fn placed(
    references: &[(String, Id)],
    defined: Vec<DefinedNote>,
) -> Result<(Vec<Node>, Vec<Node>), ImportError> {
    let mut by_label: HashMap<&str, &DefinedNote> = HashMap::new();
    for note in &defined {
        by_label.entry(&note.label).or_insert(note);
    }
    let holder = Node::container(NodeKind::Notes);
    let mut notes = Vec::new();
    let mut used: HashMap<Id, usize> = HashMap::new();
    let mut copied = 0;
    for (label, id) in references {
        let container = Node {
            id: *id,
            ..Node::container(NodeKind::Footnote).inside(holder.id)
        };
        notes.push(container);
        let Some(note) = by_label.get(label.as_str()) else {
            let empty = Node::paragraph(Default::default()).styled(StyleRef::Footnote);
            notes.push(empty.inside(*id));
            continue;
        };
        let times = used.entry(note.id).or_default();
        if *times > 0 {
            copied += note.nodes.iter().map(size_of).sum::<usize>();
        }
        if copied > MAX_COPIED_BYTES {
            return Err(ImportError::TooLarge);
        }
        *times += 1;
        notes.extend(copies(&note.nodes, note.id, *id));
    }
    if !notes.is_empty() {
        notes.insert(0, holder);
    }
    let unused = defined.iter().filter(|note| !used.contains_key(&note.id));
    let unused = unused.flat_map(|note| {
        note.nodes.iter().map(|node| {
            if node.parent != Some(note.id) {
                return node.clone();
            }
            let style = match node.style {
                StyleRef::Footnote => StyleRef::Body,
                style => style,
            };
            node.clone().styled(style).inside(None)
        })
    });
    Ok((unused.collect(), notes))
}

fn size_of(node: &Node) -> usize {
    std::mem::size_of::<Node>() + node.text().map_or(0, |text| text.as_str().len())
}

fn copies(nodes: &[Node], note: Id, new_note: Id) -> Vec<Node> {
    let mut ids = HashMap::from([(note, new_note)]);
    let mut copies = Vec::with_capacity(nodes.len());
    for node in nodes {
        let copy = Id::generate();
        ids.insert(node.id, copy);
        let parent = node.parent.and_then(|parent| ids.get(&parent).copied());
        copies.push(Node {
            id: copy,
            ..node.clone().inside(parent)
        });
    }
    copies
}
