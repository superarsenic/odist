use crate::asset::Asset;
use crate::link::is_external;
use odist_core::edit::{self, Comment};
use odist_core::{ChapterHeadings, Document, Headings, Id, NodeKind, PageSetup, StyleSheet, Text};
use std::collections::HashMap;
use std::sync::Arc;

pub type FindAsset<'a> = dyn FnMut(usize, &str) -> Option<Asset> + 'a;
pub type LinkTarget = (Id, Option<Id>);
pub type PageNumbers = HashMap<(Id, Id), String>;

pub struct Book<'a> {
    pub title: &'a str,
    pub project: &'a str,
    pub chapters: &'a [BookChapter],
    pub sheet: &'a StyleSheet,
    pub setup: PageSetup,
    pub language: Option<&'a str>,
    pub created_ms: Option<i64>,
    pub pages: &'a PageNumbers,
    pub place_of_link: fn(&str) -> Option<LinkTarget>,
}

pub struct BookChapter {
    pub name: Arc<str>,
    pub document: Document,
}

type Place = (usize, Id);

pub struct Targets {
    names: HashMap<Place, String>,
    chapters: HashMap<Id, usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CommentEvent {
    End,
    Start,
    EndWhereItStarts,
}

pub struct CommentPlace {
    pub offset: u32,
    pub event: CommentEvent,
    pub comment: usize,
}

impl Book<'_> {
    pub fn headings(&self) -> Vec<Headings> {
        let styles = self.sheet.resolved();
        let listed: Vec<ChapterHeadings> = self
            .chapters
            .iter()
            .map(|chapter| {
                ChapterHeadings::of(&chapter.document, Arc::clone(&chapter.name), styles)
            })
            .collect();
        let chapters = self.chapters.iter();
        chapters
            .map(|chapter| Headings::of(&chapter.document, styles, &listed))
            .collect()
    }

    pub fn authors(&self) -> String {
        let mut authors: Vec<String> = Vec::new();
        for chapter in self.chapters {
            let author = edit::ChapterDetails::of(&chapter.document).author;
            if !author.is_empty() && !authors.contains(&author) {
                authors.push(author);
            }
        }
        authors.join("; ")
    }

    pub fn shown_title(&self) -> String {
        let only = self.chapters.first().filter(|_| self.chapters.len() == 1);
        let own = only.map(|chapter| edit::ChapterDetails::of(&chapter.document).title);
        own.filter(|title| !title.is_empty())
            .unwrap_or_else(|| self.title.to_owned())
    }

    pub fn targets(&self, headings: &[Headings]) -> Targets {
        let mut targets = Targets {
            names: HashMap::new(),
            chapters: HashMap::new(),
        };
        for (index, chapter) in self.chapters.iter().enumerate() {
            targets
                .chapters
                .entry(chapter.document.id())
                .or_insert(index);
        }
        for (index, chapter) in self.chapters.iter().enumerate() {
            for node in chapter.document.blocks() {
                for run in node.text().map_or(&[][..], Text::runs) {
                    if let Some(link) = run.marks.link.as_deref().filter(|link| !is_external(link))
                        && let Some(place) = (self.place_of_link)(link)
                    {
                        self.want(&mut targets, index, place);
                    }
                }
                if node.kind == NodeKind::Contents
                    && let Some(headings) = headings.get(index)
                {
                    for entry in headings.shown(node) {
                        self.want(&mut targets, index, (entry.document, Some(entry.heading)));
                    }
                }
            }
        }
        targets
    }

    fn want(&self, targets: &mut Targets, from: usize, place: LinkTarget) {
        if let Some(place) = self.place_in(targets, from, place) {
            let number = targets.names.len() + 1;
            let name = targets.names.entry(place);
            name.or_insert_with(|| format!("_Ref{number}"));
        }
    }

    fn place_in(
        &self,
        targets: &Targets,
        from: usize,
        (document, paragraph): LinkTarget,
    ) -> Option<Place> {
        let is_here = self.chapters.get(from)?.document.id() == document;
        let index = if is_here {
            from
        } else {
            *targets.chapters.get(&document)?
        };
        let document = &self.chapters.get(index)?.document;
        let block = match paragraph {
            None => document.first_block()?.id,
            Some(paragraph) if document.node(paragraph)?.is_container() => {
                document.first_block_within(paragraph)?.id
            }
            Some(paragraph) => paragraph,
        };
        Some((index, block))
    }

    pub fn target<'t>(
        &self,
        targets: &'t Targets,
        from: usize,
        place: LinkTarget,
    ) -> Option<&'t str> {
        let place = self.place_in(targets, from, place)?;
        targets.name_at(place.0, place.1)
    }
}

impl Targets {
    pub fn name_at(&self, chapter: usize, block: Id) -> Option<&str> {
        self.names.get(&(chapter, block)).map(String::as_str)
    }
}

pub fn comment_places(document: &Document, comments: &[Comment]) -> HashMap<Id, Vec<CommentPlace>> {
    let mut places: HashMap<Id, Vec<CommentPlace>> = HashMap::new();
    for (index, comment) in comments.iter().enumerate() {
        let (mut start, mut end) = (comment.start, comment.end);
        let is_holder = |id| document.node(id).is_some_and(|node| node.is_container());
        if is_holder(start.node)
            && let Some(first) = document.first_block_within(start.node)
        {
            (start.node, start.offset.0) = (first.id, 0);
        }
        if is_holder(end.node)
            && let Some(last) = document.last_block_within(end.node)
        {
            (end.node, end.offset.0) = (last.id, last.text_length());
        }
        let end_event = if start == end {
            CommentEvent::EndWhereItStarts
        } else {
            CommentEvent::End
        };
        for (position, event) in [(start, CommentEvent::Start), (end, end_event)] {
            places.entry(position.node).or_default().push(CommentPlace {
                offset: position.offset.0,
                event,
                comment: index,
            });
        }
    }
    for places in places.values_mut() {
        places.sort_by_key(|place| (place.offset, place.event, place.comment));
    }
    places
}
