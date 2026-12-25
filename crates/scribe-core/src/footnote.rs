use crate::id_map::IdBuildHasher;
use crate::{Document, Id, InlineObject, MarkRun, Node, Position, Text};
use serde_json::{Value, json};
use std::collections::HashSet;

pub const FOOTNOTE_OBJECT: &str = "footnote-mark";

const NOTE: &str = "note";

impl InlineObject {
    pub fn footnote_mark(note: Id) -> Self {
        Self {
            kind: FOOTNOTE_OBJECT.into(),
            data: json!({ NOTE: note.to_string() }),
        }
    }

    pub fn footnote(&self) -> Option<Id> {
        if &*self.kind != FOOTNOTE_OBJECT {
            return None;
        }
        Id::parse(self.data.get(NOTE)?.as_str()?)
    }

    #[must_use]
    pub fn marking(&self, note: Id) -> Self {
        let mut marking = self.clone();
        if let Value::Object(data) = &mut marking.data {
            data.insert(NOTE.to_owned(), note.to_string().into());
        }
        marking
    }
}

impl MarkRun {
    pub(crate) fn footnote(&self) -> Option<Id> {
        self.marks.object.as_ref()?.footnote()
    }
}

impl Node {
    pub(crate) fn has_footnote_marks(&self) -> bool {
        let mut runs = self.text().map_or(&[][..], Text::runs).iter();
        runs.any(|run| run.footnote().is_some())
    }

    pub(crate) fn footnote_marks(&self) -> impl Iterator<Item = (Id, Position)> {
        let id = self.id;
        self.text()
            .map_or(&[][..], Text::runs)
            .iter()
            .scan(0, |offset, run| {
                let from = *offset;
                *offset += run.length;
                Some((from..*offset, run.footnote()))
            })
            .filter_map(|(covered, note)| Some((covered, note?)))
            .flat_map(move |(covered, note)| {
                covered.map(move |offset| (note, Position::new(id, offset)))
            })
    }
}

impl Document {
    pub fn footnote_marks(&self) -> Vec<(Id, Position)> {
        self.footnote_marks_among(self.body_roots())
    }

    pub(crate) fn footnote_marks_in_notes(&self) -> Vec<(Id, Position)> {
        let notes = self.notes().map_or(&[][..], |notes| notes.children());
        self.footnote_marks_among(notes)
    }

    fn footnote_marks_among(&self, siblings: &[Id]) -> Vec<(Id, Position)> {
        let mut on_the_way: HashSet<Id, IdBuildHasher> = HashSet::default();
        for id in self.noted.iter() {
            let way = std::iter::successors(self.node(*id), |node| self.node(node.parent?));
            for node in way {
                if !on_the_way.insert(node.id) {
                    break;
                }
            }
        }
        let mut marks = Vec::new();
        let mut open = vec![siblings.iter()];
        while let Some(siblings) = open.last_mut() {
            if on_the_way.is_empty() {
                break;
            }
            let Some(id) = siblings.find(|id| on_the_way.remove(*id)) else {
                open.pop();
                continue;
            };
            if let Some(node) = self.node(*id) {
                marks.extend(node.footnote_marks());
                open.push(node.children().iter());
            }
        }
        marks
    }
}
