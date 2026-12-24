use crate::{Document, Id, InlineObject, MarkRun, Node, Position, Text};
use serde_json::{Value, json};
use std::sync::Arc;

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
        self.body_blocks()
            .flat_map(|node| Arc::as_ref(node).footnote_marks())
            .collect()
    }
}
