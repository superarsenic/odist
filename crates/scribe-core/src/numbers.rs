use crate::edit::changes_footnotes;
use crate::id_map::IdMap;
use crate::{
    Document, Id, LIST_LEVEL_COUNT, ListItem, ListKind, NodeKind, Operation, Transaction,
    attribute, roman_numeral,
};
use std::collections::{BTreeSet, HashMap, HashSet};

const LETTERS: u32 = 26;
const LARGEST_ROMAN_NUMERAL: u32 = 3999;
const FEW: usize = 8;

type Counters = [u32; LIST_LEVEL_COUNT as usize];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Counted {
    counters: Counters,
    number: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct NoteNumber {
    number: u32,
    first_block: Option<Id>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Numbers {
    items: IdMap<Counted>,
    notes: IdMap<NoteNumber>,
}

#[derive(Default)]
struct Touched {
    blocks: HashSet<Id>,
    gaps: HashSet<(Option<Id>, Option<Id>)>,
    changes_footnotes: bool,
}

impl Touched {
    fn by(transaction: &Transaction, document: &Document) -> Self {
        let mut touched = Self::default();
        for operation in &transaction.operations {
            touched.changes_footnotes |= changes_footnotes(document, operation);
            match operation {
                Operation::InsertNode { node, .. } => {
                    touched.blocks.insert(node.id);
                }
                Operation::RemoveNode { after, node } => {
                    touched.gaps.insert((node.parent, *after));
                    touched.blocks.insert(node.id);
                }
                Operation::MoveNode {
                    node,
                    from_parent,
                    from_after,
                    ..
                } => {
                    touched.gaps.insert((*from_parent, *from_after));
                    touched.blocks.insert(*node);
                }
                Operation::SetAttribute { node, name, .. } if &**name == attribute::LIST => {
                    touched.blocks.insert(*node);
                }
                _ => {}
            }
        }
        touched
    }

    fn places(&self, document: &Document) -> HashMap<Option<Id>, Vec<Edge>> {
        let mut places: HashMap<Option<Id>, Vec<Edge>> = HashMap::new();
        for id in &self.blocks {
            if let Some(node) = document.node(*id) {
                places.entry(node.parent).or_default().push(Edge::At(*id));
            }
        }
        for (parent, after) in &self.gaps {
            let edge = match after {
                None => Edge::Start,
                Some(after) => Edge::After(*after),
            };
            let still_there = |id: &Id| {
                document
                    .node(*id)
                    .is_some_and(|node| node.parent == *parent)
            };
            if after.as_ref().is_none_or(still_there) {
                places.entry(*parent).or_default().push(edge);
            }
        }
        places
    }
}

enum Edge {
    Start,
    At(Id),
    After(Id),
}

impl Numbers {
    pub fn of(document: &Document) -> Self {
        let mut numbers = Self::default();
        let mut changed = Vec::new();
        let mut open = vec![None];
        while let Some(parent) = open.pop() {
            let siblings = document.siblings(parent);
            numbers.count(
                document,
                siblings,
                (0..siblings.len()).collect(),
                &mut changed,
            );
            let holds_others =
                |id: &&Id| document.node(**id).is_some_and(|node| node.is_container());
            open.extend(siblings.iter().filter(holds_others).copied().map(Some));
        }
        numbers.count_notes(document, &mut changed);
        numbers
    }

    pub fn list_number(&self, block: Id) -> Option<u32> {
        self.items.get(&block)?.number
    }

    pub fn footnote(&self, note: Id) -> Option<u32> {
        self.notes.get(&note).map(|note| note.number)
    }

    pub fn footnote_starting_at(&self, document: &Document, block: Id) -> Option<u32> {
        let note = self.notes.get(&document.footnote_holding(block)?)?;
        (note.first_block == Some(block)).then_some(note.number)
    }

    pub fn follow(&mut self, document: &Document, transaction: &Transaction) -> Vec<Id> {
        let touched = Touched::by(transaction, document);
        let mut changed = Vec::new();
        for id in &touched.blocks {
            if document.node(*id).is_none() {
                self.items.remove(id);
            }
        }
        let places = touched.places(document);
        for (parent, edges) in &places {
            let siblings = document.siblings(*parent);
            self.count(
                document,
                siblings,
                indexes_of(siblings, edges),
                &mut changed,
            );
        }
        if touched.changes_footnotes {
            self.count_notes(document, &mut changed);
        } else {
            self.follow_first_blocks(document, places.keys().flatten(), &mut changed);
        }
        let mut seen = HashSet::new();
        changed.retain(|id| seen.insert(*id) && document.node(*id).is_some());
        changed
    }

    fn count(
        &mut self,
        document: &Document,
        siblings: &[Id],
        mut starts: BTreeSet<usize>,
        changed: &mut Vec<Id>,
    ) {
        while let Some(start) = starts.pop_first() {
            let mut counters = self.counters_before(document, siblings, start);
            for (index, id) in siblings.iter().enumerate().skip(start) {
                let is_start = starts.remove(&index);
                let Some(node) = document.node(*id) else {
                    continue;
                };
                if node.is_container() {
                    continue;
                }
                let now = node.list().map(|item| counted(item, counters));
                let before = match now {
                    Some(now) => self.items.insert(*id, now),
                    None => self.items.remove(id),
                };
                if before.and_then(|item| item.number) != now.and_then(|item| item.number) {
                    changed.push(*id);
                }
                counters = now.map(|item| item.counters).unwrap_or_default();
                let is_settled = before.map(|item| item.counters) == now.map(|item| item.counters);
                if is_settled && !is_start && !starts.contains(&(index + 1)) {
                    break;
                }
            }
        }
    }

    fn counters_before(&self, document: &Document, siblings: &[Id], index: usize) -> Counters {
        siblings
            .iter()
            .take(index)
            .rev()
            .find(|id| document.node(**id).is_some_and(|node| !node.is_container()))
            .and_then(|id| self.items.get(id))
            .map(|item| item.counters)
            .unwrap_or_default()
    }

    fn count_notes(&mut self, document: &Document, changed: &mut Vec<Id>) {
        let marks = document.footnote_marks();
        let mut notes: IdMap<NoteNumber> = IdMap::default();
        for (note, _) in &marks {
            let number = u32::try_from(notes.len())
                .unwrap_or(u32::MAX)
                .saturating_add(1);
            notes.entry(*note).or_insert_with(|| NoteNumber {
                number,
                first_block: document.first_block_within(*note).map(|block| block.id),
            });
        }
        let before = std::mem::replace(&mut self.notes, notes);
        for (note, place) in marks {
            let now = self.notes.get(&note);
            let former = before.get(&note);
            if now.map(|note| note.number) != former.map(|note| note.number) {
                changed.push(place.node);
            }
            if now != former {
                changed.extend(
                    [former, now]
                        .into_iter()
                        .flatten()
                        .filter_map(|note| note.first_block),
                );
            }
        }
        for (note, former) in &before {
            if !self.notes.contains_key(note) {
                changed.extend(former.first_block);
            }
        }
    }

    fn follow_first_blocks<'a>(
        &mut self,
        document: &Document,
        parents: impl Iterator<Item = &'a Id>,
        changed: &mut Vec<Id>,
    ) {
        let note_around = |id: &Id| {
            let mut around = document
                .node(*id)
                .into_iter()
                .chain(document.ancestors(*id));
            around
                .find(|node| node.kind == NodeKind::Footnote)
                .map(|node| node.id)
        };
        for note in parents.filter_map(note_around) {
            let first = document.first_block_within(note).map(|block| block.id);
            if let Some(known) = self.notes.get_mut(&note)
                && known.first_block != first
            {
                changed.extend([known.first_block, first].into_iter().flatten());
                known.first_block = first;
            }
        }
    }
}

fn indexes_of(siblings: &[Id], edges: &[Edge]) -> BTreeSet<usize> {
    let known: Option<IdMap<usize>> = (edges.len() > FEW).then(|| {
        let indexed = siblings.iter().enumerate();
        indexed.map(|(index, id)| (*id, index)).collect()
    });
    let index_of = |id: &Id| match &known {
        Some(known) => known.get(id).copied(),
        None => siblings.iter().position(|sibling| sibling == id),
    };
    let mut indexes = BTreeSet::new();
    for edge in edges {
        match edge {
            Edge::Start => indexes.extend([0]),
            Edge::At(id) => indexes.extend(index_of(id).into_iter().flat_map(|at| [at, at + 1])),
            Edge::After(id) => indexes.extend(index_of(id).map(|at| at + 1)),
        }
    }
    indexes.split_off(&siblings.len());
    indexes
}

fn counted(item: ListItem, mut counters: Counters) -> Counted {
    let level = usize::from(item.level);
    if item.kind == ListKind::Continuation {
        return Counted {
            counters,
            number: None,
        };
    }
    let is_numbered = item.kind == ListKind::Number;
    let deeper = level + usize::from(is_numbered);
    counters
        .iter_mut()
        .skip(deeper)
        .for_each(|count| *count = 0);
    let number = counters
        .get_mut(level)
        .filter(|_| is_numbered)
        .map(|count| {
            *count = item.start.map_or(count.saturating_add(1), u32::from);
            *count
        });
    Counted { counters, number }
}

impl ListItem {
    pub fn label(self, number: Option<u32>) -> String {
        const BULLETS: [&str; 3] = ["•", "◦", "▪"];
        let shape = usize::from(self.level) % BULLETS.len();
        match self.kind {
            ListKind::Bullet => BULLETS[shape].to_owned(),
            ListKind::Number => format!("{}.", number_text(number.unwrap_or(0), shape)),
            ListKind::Task if self.checked => "☑".to_owned(),
            ListKind::Task => "☐".to_owned(),
            ListKind::Continuation => String::new(),
        }
    }
}

fn number_text(number: u32, shape: usize) -> String {
    match shape {
        1 => letters(number),
        2 if number <= LARGEST_ROMAN_NUMERAL => roman_numeral(number).to_lowercase(),
        _ => number.to_string(),
    }
}

fn letters(mut number: u32) -> String {
    let mut letters = Vec::new();
    while let Some(rest) = number.checked_sub(1) {
        letters.extend(char::from_digit(rest % LETTERS + 10, 36));
        number = rest / LETTERS;
    }
    letters.iter().rev().collect()
}
