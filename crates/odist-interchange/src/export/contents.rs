use super::content::ContentOf;
use super::goal::{Goal, GoalHeading};
use odist_core::edit::heading_title;
use odist_core::{ContentsEntry, Document, Headings, Id, Node, NodeKind, StyleSheet};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[derive(Clone, Debug, Default)]
pub struct Listed {
    pub headings: Arc<Headings>,
    pub goals: HashMap<(Id, Id), Arc<Goal>>,
    pub links: HashMap<Arc<str>, Arc<Goal>>,
}

pub struct NestedEntry {
    pub depth: usize,
    pub entry: ContentsEntry,
}

impl Listed {
    pub fn own(document: &Document, sheet: &StyleSheet) -> Self {
        let headings = Headings::of(document, sheet.resolved(), &[]);
        let goals = headings_to_link(document, sheet)
            .into_iter()
            .map(|(id, heading)| {
                let goal = Goal {
                    is_own: true,
                    heading: Some(heading),
                    ..Goal::default()
                };
                ((document.id(), id), Arc::new(goal))
            });
        Self {
            headings: headings.into(),
            goals: goals.collect(),
            links: HashMap::new(),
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

    pub fn goal_of(&self, entry: &ContentsEntry) -> Option<&Arc<Goal>> {
        self.goals.get(&(entry.document, entry.heading))
    }
}

pub fn headings_to_link(document: &Document, sheet: &StyleSheet) -> HashMap<Id, GoalHeading> {
    let content = ContentOf::new(document, sheet);
    let mut taken = HashSet::new();
    let mut headings = HashMap::new();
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
            headings.insert(node.id, GoalHeading { anchor, title });
        }
    }
    headings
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
