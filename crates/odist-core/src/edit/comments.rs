use super::annotating::{annotate, unmark, with_replies};
use super::builder::Builder;
use super::revisions::{REVISIONS, revised_parts};
use crate::{
    Annotation, AnnotationRole, Document, Id, Operation, Position, Selection, Transaction,
};
use serde_json::{Map, Value};
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use thiserror::Error;

pub const COMMENT: &str = "comment";

const AUTHOR_NAME: &str = "authorName";
const RESOLVED: &str = "resolved";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum CommentError {
    #[error("A comment needs some text.")]
    Empty,
    #[error("Comments cannot be made here.")]
    NotHere,
    #[error("The comment does not exist any more.")]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Remark {
    pub id: Id,
    pub author: Id,
    pub author_name: String,
    pub created_ms: i64,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comment {
    pub remark: Remark,
    pub is_resolved: bool,
    pub start: Position,
    pub end: Position,
    pub replies: Vec<Remark>,
}

#[derive(Clone, Copy, Debug)]
pub struct Author<'a> {
    pub id: Id,
    pub name: &'a str,
}

pub fn add_comment(
    document: &Document,
    selection: Selection,
    author: Author,
    text: &str,
    now_ms: i64,
) -> Result<Transaction, CommentError> {
    let record = record_of(None, author, text, now_ms)?;
    let added = annotate(document, selection, &record, AnnotationRole::Range);
    if added.operations.is_empty() {
        return Err(CommentError::NotHere);
    }
    Ok(added)
}

pub fn reply_to_comment(
    document: &Document,
    selection: Selection,
    comment: Id,
    author: Author,
    text: &str,
    now_ms: i64,
) -> Result<Transaction, CommentError> {
    let answered = known(document, comment)?;
    let thread = if starts_a_thread(document, answered) {
        answered.id
    } else {
        known(document, answered.parent.unwrap_or(answered.id))?.id
    };
    let record = record_of(Some(thread), author, text, now_ms)?;
    let mut builder = Builder::new(document, selection);
    builder.push(Operation::InsertAnnotation(Arc::new(record)));
    Ok(builder.finish_keeping_selection())
}

pub fn change_comment(
    document: &Document,
    selection: Selection,
    remark: Id,
    text: &str,
) -> Result<Transaction, CommentError> {
    let from = known(document, remark)?;
    let to = Annotation {
        text: written(text)?.into(),
        ..Annotation::clone(from)
    };
    Ok(replaced(document, selection, from, to))
}

pub fn resolve_comment(
    document: &Document,
    selection: Selection,
    comment: Id,
    is_resolved: bool,
) -> Result<Transaction, CommentError> {
    let from = known(document, comment)?;
    let mut data = from.data.as_object().cloned().unwrap_or_default();
    if is_resolved {
        data.insert(RESOLVED.into(), true.into());
    } else {
        data.remove(RESOLVED);
    }
    let to = Annotation {
        data: data.into(),
        ..Annotation::clone(from)
    };
    Ok(replaced(document, selection, from, to))
}

pub fn delete_comment(
    document: &Document,
    selection: Selection,
    remark: Id,
) -> Result<Transaction, CommentError> {
    let record = known(document, remark)?;
    let mut builder = Builder::new(document, selection);
    if record.parent.is_some() {
        for record in with_replies(document, HashSet::from([remark])) {
            builder.push(Operation::RemoveAnnotation(record));
        }
    } else {
        unmark(&mut builder, remark);
    }
    Ok(builder.finish_keeping_selection())
}

pub fn comments(document: &Document) -> Vec<Comment> {
    let mut threads: BTreeMap<Id, &Arc<Annotation>> = BTreeMap::new();
    let mut replies: HashMap<Id, Vec<Remark>> = HashMap::new();
    for record in document.annotations().filter(|record| is_comment(record)) {
        match record.parent {
            Some(thread) if !starts_a_thread(document, record) => {
                replies.entry(thread).or_default().push(remark_of(record));
            }
            _ => {
                threads.insert(record.id, record);
            }
        }
    }
    if threads.is_empty() {
        return Vec::new();
    }
    let mut places: Vec<(Id, Position, Position)> = Vec::new();
    let mut place = |id: Id, start: Position, end: Position| {
        let is_on_words = |record: &&Arc<Annotation>| record.parent.is_none();
        if threads.get(&id).is_some_and(is_on_words) {
            match places.iter_mut().find(|(known, ..)| *known == id) {
                Some((_, _, last)) => *last = end,
                None => places.push((id, start, end)),
            }
        }
    };
    let mut open: Vec<Id> = document.roots().iter().rev().copied().collect();
    while let Some(node) = open.pop().and_then(|id| document.node(id)) {
        for mark in node.annotations.iter() {
            let end = Position::new(node.id, node.text_length());
            place(mark.annotation, Position::new(node.id, 0), end);
        }
        let mut start = 0;
        for run in node.text().into_iter().flat_map(|text| text.runs()) {
            let end = start + run.length;
            for mark in run.marks.annotations.iter() {
                let range = [start, end].map(|offset| Position::new(node.id, offset));
                place(mark.annotation, range[0], range[1]);
            }
            start = end;
        }
        open.extend(node.children().iter().rev().copied());
    }
    if threads.values().any(|record| record.parent.is_some()) {
        for part in revised_parts(document) {
            let asked = threads.values();
            let asked = asked.filter(|record| record.parent == Some(part.id));
            if let Some((start, end)) = part.place.range(document) {
                places.extend(asked.map(|record| (record.id, start, end)));
            }
        }
        places.sort_by(|one, other| {
            let order = document.compare_positions(one.1, other.1);
            order.unwrap_or(Ordering::Equal)
        });
    }
    let comment = |(id, start, end)| {
        let record = threads.get(&id)?;
        let mut replies = replies.remove(&id).unwrap_or_default();
        replies.sort_by_key(|reply| (reply.created_ms, reply.id));
        Some(Comment {
            remark: remark_of(record),
            is_resolved: record.data.get(RESOLVED).and_then(Value::as_bool) == Some(true),
            start,
            end,
            replies,
        })
    };
    places.into_iter().filter_map(comment).collect()
}

fn is_comment(record: &Annotation) -> bool {
    &*record.kind == COMMENT
}

fn starts_a_thread(document: &Document, record: &Annotation) -> bool {
    record.parent.is_none_or(|parent| {
        let parent = document.annotation(parent);
        parent.is_some_and(|parent| &*parent.kind == REVISIONS)
    })
}

fn known(document: &Document, id: Id) -> Result<&Arc<Annotation>, CommentError> {
    let record = document.annotation(id).filter(|record| is_comment(record));
    record.ok_or(CommentError::Unknown)
}

fn written(text: &str) -> Result<&str, CommentError> {
    let text = text.trim();
    (!text.is_empty())
        .then_some(text)
        .ok_or(CommentError::Empty)
}

fn record_of(
    parent: Option<Id>,
    author: Author,
    text: &str,
    now_ms: i64,
) -> Result<Annotation, CommentError> {
    let mut data = Map::new();
    let name = author.name.trim();
    if !name.is_empty() {
        data.insert(AUTHOR_NAME.into(), name.into());
    }
    Ok(Annotation {
        id: Id::generate(),
        kind: COMMENT.into(),
        author: author.id,
        created_ms: now_ms,
        parent,
        text: written(text)?.into(),
        former_look: None,
        data: data.into(),
    })
}

fn remark_of(record: &Arc<Annotation>) -> Remark {
    let name = record.data.get(AUTHOR_NAME).and_then(Value::as_str);
    Remark {
        id: record.id,
        author: record.author,
        author_name: name.unwrap_or_default().to_owned(),
        created_ms: record.created_ms,
        text: record.text.to_string(),
    }
}

fn replaced(
    document: &Document,
    selection: Selection,
    from: &Arc<Annotation>,
    to: Annotation,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    if **from != to {
        builder.push(Operation::ChangeAnnotation {
            from: Arc::clone(from),
            to: Arc::new(to),
        });
    }
    builder.finish_keeping_selection()
}
