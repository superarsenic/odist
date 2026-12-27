use super::content::ContentOf;
use odist_core::edit::heading_title;
use odist_core::{ContentsEntry, Document, Headings, Id, Node, NodeKind, StyleSheet};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[derive(Clone, Debug, Default)]
pub struct Listed {
    pub headings: Arc<Headings>,
    pub addresses: HashMap<(Id, Id), String>,
}

pub struct NestedEntry {
    pub depth: usize,
    pub entry: ContentsEntry,
}

impl Listed {
    pub fn own(document: &Document, sheet: &StyleSheet) -> Self {
        let headings = Headings::of(document, sheet.resolved(), &[]);
        let anchors = markdown_anchors(document, sheet).into_iter();
        let addresses =
            anchors.map(|(heading, anchor)| ((document.id(), heading), format!("#{anchor}")));
        Self {
            headings: headings.into(),
            addresses: addresses.collect(),
        }
    }

    pub fn entries_of(&self, contents: &Node) -> Vec<NestedEntry> {
        let mut around: Vec<u8> = Vec::new();
        let entries = self.headings.shown(contents).map(|entry| {
            while around.last().is_some_and(|level| *level >= entry.level) {
                around.pop();
            }
            let depth = around.len();
            around.push(entry.level);
            NestedEntry { depth, entry }
        });
        entries.collect()
    }

    pub fn address_of(&self, entry: &ContentsEntry) -> Option<&str> {
        let address = self.addresses.get(&(entry.document, entry.heading));
        address.map(String::as_str)
    }
}

pub fn markdown_anchors(document: &Document, sheet: &StyleSheet) -> HashMap<Id, String> {
    let content = ContentOf::new(document, sheet);
    let mut taken = HashSet::new();
    let mut anchors = HashMap::new();
    for node in document.body_blocks() {
        let is_in_cell = document
            .ancestors(node.id)
            .any(|holder| holder.kind == NodeKind::Cell);
        let title = heading_title(node);
        if is_in_cell || title.is_empty() || content.heading_level(node.style) == 0 {
            continue;
        }
        let anchor = anchor_of(&title);
        let numbered = (1..).map(|number| format!("{anchor}-{number}"));
        let mut free = std::iter::once(anchor.clone()).chain(numbered);
        if let Some(anchor) = free.find(|anchor| !taken.contains(anchor)) {
            taken.insert(anchor.clone());
            anchors.insert(node.id, anchor);
        }
    }
    anchors
}

fn anchor_of(title: &str) -> String {
    let letters = title.chars().flat_map(char::to_lowercase);
    let kept = letters.filter_map(|letter| match letter {
        ' ' => Some('-'),
        '-' | '_' => Some(letter),
        letter => letter.is_alphanumeric().then_some(letter),
    });
    kept.collect()
}
