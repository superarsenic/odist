use super::book::{Book, BookChapter, CommentPlace, comment_places};
use super::pieces::changed_ends;
use crate::export::ContentOf;
use odist_core::edit::{self, Comment};
use odist_core::{AnnotationSet, Document, Headings, Id, Marks};
use std::collections::{HashMap, HashSet};

impl<'a> Chapter<'a> {
    pub fn of(
        book: &Book<'a>,
        index: usize,
        chapter: &'a BookChapter,
        headings: Option<&'a Headings>,
    ) -> Self {
        let document = &chapter.document;
        let comments = edit::comments(document);
        Self {
            index,
            document,
            content: ContentOf::new(document, book.sheet),
            headings,
            places: comment_places(document, &comments),
            comments,
            ends: changed_ends(document),
            repeated_notes: repeated_notes(document),
        }
    }
}

fn repeated_notes(document: &Document) -> HashSet<Id> {
    let mut seen = HashSet::new();
    let marks = document.footnote_marks().into_iter();
    marks
        .map(|(note, _)| note)
        .filter(|note| !seen.insert(*note))
        .collect()
}

pub struct Chapter<'a> {
    pub index: usize,
    pub document: &'a Document,
    pub content: ContentOf<'a>,
    pub headings: Option<&'a Headings>,
    pub comments: Vec<Comment>,
    pub places: HashMap<Id, Vec<CommentPlace>>,
    pub ends: HashMap<Id, AnnotationSet>,
    pub repeated_notes: HashSet<Id>,
}

#[derive(Clone)]
pub struct Place {
    pub width: f64,
    pub height: f64,
    pub boxed: Marks,
    pub is_in_note: bool,
    pub is_framed: bool,
}
