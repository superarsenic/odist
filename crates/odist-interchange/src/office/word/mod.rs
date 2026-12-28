mod blocks;
mod look;
mod numbering;
mod parts;
mod reading;
mod runs;
mod styles;
mod table;

pub use reading::{KeepPicture, MAX_OFFICE_BYTES, OfficeImport, from_word};

use super::WriteError;
use super::book::{Book, CommentPlace, Targets, comment_places};
use super::flow::{Section, flow_of};
use super::package::Package;
use super::pieces::changed_ends;
use super::xml::Xml;
use crate::asset::Asset;
use crate::export::ContentOf;
use numbering::Numbering;
use odist_core::edit::{self, Comment};
use odist_core::{AnnotationSet, Document, Headings, Id, Marks, NotePlace, PageGeometry, StyleRef};
use parts::Relations;
use std::collections::{HashMap, HashSet};
use styles::StyleNames;

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const HYPERLINK: &str = "Hyperlink";
const NOTE_MARK: &str = "FootnoteReference";
const BOX_LABEL: &str = "BoxLabel";

pub type FindAsset<'a> = dyn FnMut(usize, &str) -> Option<Asset> + 'a;

pub fn write_word(
    book: &Book,
    find_asset: &mut FindAsset,
    is_cancelled: &dyn Fn() -> bool,
) -> Result<Vec<u8>, WriteError> {
    let headings = book.headings();
    let geometry = book.setup.in_points();
    let mut word = Word {
        book,
        find_asset,
        is_cancelled,
        names: StyleNames::of(book.sheet.styles()),
        targets: book.targets(&headings),
        body_size: book.sheet.resolved().paragraph(StyleRef::Body).font_size,
        restarts_notes: restarts_notes(book, geometry.columns),
        geometry,
        numbering: Numbering::default(),
        package: Package::new(),
        media: HashMap::new(),
        body_links: Relations::default(),
        note_links: Relations::default(),
        notes: Xml::default(),
        note_count: 0,
        written_notes: HashMap::new(),
        comments: Vec::new(),
        placed_comments: HashMap::new(),
        starts_note: false,
        last_id: 0,
        needs_page_break: false,
        problem: None,
    };
    let mut body = Xml::default();
    for (index, chapter) in book.chapters.iter().enumerate() {
        let document = &chapter.document;
        let comments = edit::comments(document);
        let chapter = Chapter {
            index,
            document,
            content: ContentOf::new(document, book.sheet),
            headings: headings.get(index),
            places: comment_places(document, &comments),
            comments,
            ends: changed_ends(document),
            repeated_notes: repeated_notes(document),
        };
        word.chapter(&mut body, &chapter)?;
    }
    word.finish(&body)
}

fn restarts_notes(book: &Book, columns: u8) -> bool {
    let has_one_section = |document: &Document| {
        let content = ContentOf::new(document, book.sheet);
        let (items, _) = flow_of(&content, columns, false);
        items.iter().all(|item| item.ended_section.is_none())
    };
    let mut chapters = book.chapters.iter();
    book.chapters.len() > 1 && chapters.all(|chapter| has_one_section(&chapter.document))
}

fn repeated_notes(document: &Document) -> HashSet<Id> {
    let mut seen = HashSet::new();
    let marks = document.footnote_marks().into_iter();
    marks
        .map(|(note, _)| note)
        .filter(|note| !seen.insert(*note))
        .collect()
}

struct Chapter<'a> {
    index: usize,
    document: &'a Document,
    content: ContentOf<'a>,
    headings: Option<&'a Headings>,
    comments: Vec<Comment>,
    places: HashMap<Id, Vec<CommentPlace>>,
    ends: HashMap<Id, AnnotationSet>,
    repeated_notes: HashSet<Id>,
}

#[derive(Clone)]
struct Place {
    width: f64,
    height: f64,
    boxed: Marks,
    is_in_note: bool,
    is_framed: bool,
}

struct Remark {
    author: String,
    created_ms: i64,
    text: String,
    is_resolved: bool,
    thread: usize,
}

struct Word<'a, 'f> {
    book: &'a Book<'a>,
    find_asset: &'f mut FindAsset<'f>,
    is_cancelled: &'a dyn Fn() -> bool,
    names: StyleNames,
    targets: Targets,
    body_size: f64,
    restarts_notes: bool,
    geometry: PageGeometry,
    numbering: Numbering,
    package: Package,
    media: HashMap<String, Option<String>>,
    body_links: Relations,
    note_links: Relations,
    notes: Xml,
    note_count: u32,
    written_notes: HashMap<(usize, Id), u32>,
    comments: Vec<Remark>,
    placed_comments: HashMap<(usize, Id), (usize, bool)>,
    starts_note: bool,
    last_id: u32,
    needs_page_break: bool,
    problem: Option<WriteError>,
}

impl Word<'_, '_> {
    fn chapter(&mut self, xml: &mut Xml, chapter: &Chapter) -> Result<(), WriteError> {
        let is_first = chapter.index == 0;
        let is_last = chapter.index + 1 == self.book.chapters.len();
        let (mut items, last) = flow_of(&chapter.content, self.geometry.columns, is_first);
        if !is_last && let Some(item) = items.last_mut() {
            item.ended_section = Some(last);
        }
        let mut columns = last.columns;
        let widths = items.iter().rev().map(|item| {
            columns = item
                .ended_section
                .map_or(columns, |section| section.columns);
            self.column(columns)
        });
        let mut widths: Vec<f64> = widths.collect();
        widths.reverse();
        let place = Place {
            width: self.column(last.columns),
            height: self.geometry.height - self.geometry.margins.top - self.geometry.margins.bottom,
            boxed: Marks::default(),
            is_in_note: false,
            is_framed: false,
        };
        let is_empty = items.is_empty();
        self.blocks(xml, chapter, items, &place, |index| {
            widths.get(index).copied().unwrap_or(place.width)
        });
        if is_empty && !is_last {
            self.spacer(xml, Some(last));
        }
        if is_last {
            let ending = self.section_xml(last);
            xml.add(&ending);
        }
        match self.problem.take() {
            Some(problem) => Err(problem),
            None => Ok(()),
        }
    }

    fn column(&self, count: u8) -> f64 {
        let margins = self.geometry.margins;
        let whole = self.geometry.width - margins.left - margins.right;
        let count = f64::from(count.max(1));
        (whole - self.geometry.column_gap * (count - 1.0)) / count
    }

    fn next_id(&mut self) -> u32 {
        self.last_id += 1;
        self.last_id
    }

    fn links(&mut self, place: &Place) -> &mut Relations {
        if place.is_in_note {
            &mut self.note_links
        } else {
            &mut self.body_links
        }
    }

    fn note_name(&self) -> &'static str {
        match self.book.setup.note_place {
            NotePlace::EndOfChapter => "endnote",
            NotePlace::FootOfPage => "footnote",
        }
    }

    fn section_xml(&self, section: Section) -> Xml {
        let mut xml = Xml::default();
        self.write_section(&mut xml, section);
        xml
    }
}
