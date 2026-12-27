use super::{AUTHOR_NAME, is_change};
use crate::{AnnotationRole, AnnotationSet, CharOffset, Document, Id, Position};
use serde_json::Value;
use std::collections::HashMap;

const LONGEST_EXCERPT: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    Insertion,
    Deletion,
    Formatting,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub id: Id,
    pub kind: ChangeKind,
    pub author: Id,
    pub author_name: String,
    pub created_ms: i64,
    pub text: String,
    pub start: Position,
    pub end: Position,
}

pub fn has_changes(document: &Document) -> bool {
    document
        .annotations
        .values()
        .any(|record| is_change(record))
}

pub fn changes(document: &Document) -> Vec<Change> {
    if !has_changes(document) {
        return Vec::new();
    }
    let mut found: Vec<Change> = Vec::new();
    let mut places: HashMap<Id, usize> = HashMap::new();
    let mut add = |marks: &AnnotationSet, start: Position, end: Position, text: &str| {
        for mark in marks.iter() {
            let kind = match mark.role {
                AnnotationRole::Insertion => ChangeKind::Insertion,
                AnnotationRole::Deletion => ChangeKind::Deletion,
                AnnotationRole::Formatting => ChangeKind::Formatting,
                AnnotationRole::Range => continue,
            };
            if let Some(change) = places
                .get(&mark.annotation)
                .and_then(|index| found.get_mut(*index))
            {
                let is_elsewhere = change.end.node != start.node && !change.text.is_empty();
                if is_elsewhere && !text.is_empty() {
                    change.text.push(' ');
                }
                add_excerpt(&mut change.text, text);
                change.end = end;
                continue;
            }
            let record = document.annotation(mark.annotation);
            let Some(record) = record.filter(|record| is_change(record)) else {
                continue;
            };
            let name = record.data.get(AUTHOR_NAME).and_then(Value::as_str);
            let mut excerpt = String::new();
            add_excerpt(&mut excerpt, text);
            places.insert(record.id, found.len());
            found.push(Change {
                id: record.id,
                kind,
                author: record.author,
                author_name: name.unwrap_or_default().to_owned(),
                created_ms: record.created_ms,
                text: excerpt,
                start,
                end,
            });
        }
    };
    let mut open: Vec<Id> = document.roots().iter().rev().copied().collect();
    while let Some(node) = open.pop().and_then(|id| document.node(id)) {
        if node.is_container() {
            let first = document.first_block_within(node.id);
            let last = document.last_block_within(node.id);
            if let Some((first, last)) = first.zip(last) {
                let end = Position::new(last.id, last.text_length());
                add(&node.annotations, Position::new(first.id, 0), end, "");
            }
        } else {
            let at = Position::new(node.id, 0);
            add(&node.annotations, at, at, "");
        }
        let mut start = 0;
        for run in node.text().into_iter().flat_map(|text| text.runs()) {
            let end = start + run.length;
            if !run.marks.annotations.is_empty() {
                let covered = node
                    .text()
                    .and_then(|text| text.slice(CharOffset(start), CharOffset(end)));
                let covered = covered.unwrap_or_default();
                let [start, end] = [start, end].map(|offset| Position::new(node.id, offset));
                add(&run.marks.annotations, start, end, covered.as_str());
            }
            start = end;
        }
        open.extend(node.children().iter().rev().copied());
    }
    found
}

fn add_excerpt(excerpt: &mut String, text: &str) {
    let room = LONGEST_EXCERPT.saturating_sub(excerpt.chars().count());
    excerpt.extend(text.chars().take(room));
}

pub fn change_at(document: &Document, position: Position) -> Option<Id> {
    let node = document.node(position.node)?;
    let is_known = |marks: &AnnotationSet| {
        let mut marks = marks.iter();
        let found = marks.find(|mark| {
            let record = document.annotation(mark.annotation);
            record.is_some_and(|record| is_change(record))
        });
        found.map(|mark| mark.annotation)
    };
    let beside = |offset: Option<u32>| {
        let marks = node.text()?.marks_at(CharOffset(offset?))?;
        is_known(&marks.annotations)
    };
    beside(Some(position.offset.0))
        .or_else(|| beside(position.offset.0.checked_sub(1)))
        .or_else(|| {
            (position.offset.0 == 0)
                .then(|| is_known(&node.annotations))
                .flatten()
        })
}
