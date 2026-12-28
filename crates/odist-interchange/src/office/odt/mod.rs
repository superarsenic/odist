mod automatic;
mod blocks;
mod lists;
mod look;
mod masters;
mod pages;
pub mod reading;
mod runs;
mod styles;
mod table;

use super::WriteError;
use super::book::{Book, FindAsset, Targets};
use super::chapter::{Chapter, Place};
use super::flow::{FlowItem, Section, flow_of};
use super::names::StyleNames;
use super::package::Package;
use super::xml::Xml;
use automatic::Automatic;
use look::length;
use masters::Masters;
use odist_core::{Id, Marks, Node, NotePlace, PageGeometry, StyleRef};
use std::collections::HashMap;
use std::sync::Arc;

const MIME_TYPE: &str = "application/vnd.oasis.opendocument.text";
const HYPERLINK: &str = "Internet_20_link";
const CONTENTS_LINK: &str = "Index_20_Link";
const NOTE_MARK: &str = "Footnote_20_anchor";
const BOX_LABEL: &str = "Box_20_Label";

pub fn write_open_document(
    book: &Book,
    find_asset: &mut FindAsset,
    is_cancelled: &dyn Fn() -> bool,
) -> Result<Vec<u8>, WriteError> {
    let headings = book.headings();
    let mut package = Package::new();
    package.add_as_it_is("mimetype", MIME_TYPE.as_bytes())?;
    let mut writer = Writer {
        book,
        find_asset,
        is_cancelled,
        names: StyleNames::of(book.sheet.styles(), &styles::KNOWN),
        targets: book.targets(&headings),
        body_size: book.sheet.resolved().paragraph(StyleRef::Body).font_size,
        geometry: book.setup.in_points(),
        automatic: Automatic::default(),
        package,
        media: HashMap::new(),
        changes: Xml::default(),
        last_id: 0,
        placed_comments: HashMap::new(),
        written_notes: HashMap::new(),
        needs_page_break: false,
        is_at_start: true,
        masters: Masters::of(book),
        opening: None,
        carried: None,
        open_insertion: None,
        problem: None,
    };
    let mut body = Xml::default();
    for (index, chapter) in book.chapters.iter().enumerate() {
        let chapter = Chapter::of(book, index, chapter, headings.get(index));
        writer.chapter(&mut body, &chapter)?;
    }
    writer.finish(&body)
}

struct Carried {
    before: Xml,
    holder: Option<Arc<Node>>,
}

struct OpenedPage {
    master: String,
    number: Option<u32>,
}

struct Writer<'a, 'f> {
    book: &'a Book<'a>,
    find_asset: &'f mut FindAsset<'f>,
    is_cancelled: &'a dyn Fn() -> bool,
    names: StyleNames,
    targets: Targets,
    body_size: f64,
    geometry: PageGeometry,
    automatic: Automatic,
    package: Package,
    media: HashMap<String, Option<String>>,
    changes: Xml,
    last_id: u32,
    placed_comments: HashMap<(usize, Id), (String, usize, bool)>,
    written_notes: HashMap<(usize, Id), String>,
    needs_page_break: bool,
    is_at_start: bool,
    masters: Masters,
    opening: Option<String>,
    carried: Option<Carried>,
    open_insertion: Option<String>,
    problem: Option<WriteError>,
}

impl Writer<'_, '_> {
    fn chapter(&mut self, xml: &mut Xml, chapter: &Chapter) -> Result<(), WriteError> {
        let columns = self.geometry.columns;
        let (items, last) = flow_of(&chapter.content, columns, chapter.index == 0);
        let mut sections: Vec<(Section, Vec<FlowItem>)> = Vec::new();
        let mut going_on = Vec::new();
        for mut item in items {
            let ended = item.ended_section.take();
            going_on.push(item);
            if let Some(section) = ended {
                sections.push((section, std::mem::take(&mut going_on)));
            }
        }
        sections.push((last, going_on));
        let gathers_notes = self.note_class() == "endnote"
            && self.book.chapters.len() > 1
            && !chapter.document.footnote_marks().is_empty();
        let mut content = Xml::default();
        self.needs_page_break |= chapter.index > 0;
        self.opening = self.masters.opening(chapter.index);
        for (section, items) in sections {
            self.section(&mut content, chapter, section, items);
        }
        if gathers_notes {
            let mut notes = Xml::default();
            notes.within("style:section-properties", &[], |xml| {
                xml.leaf(
                    "text:notes-configuration",
                    &[
                        ("text:note-class", &"endnote"),
                        ("text:start-value", &0),
                        ("style:num-format", &"1"),
                        ("style:num-suffix", &" "),
                    ],
                );
            });
            self.wrap(xml, &notes, &content);
        } else {
            xml.add(&content);
        }
        match self.problem.take() {
            Some(problem) => Err(problem),
            None => Ok(()),
        }
    }

    fn section(
        &mut self,
        xml: &mut Xml,
        chapter: &Chapter,
        section: Section,
        items: Vec<FlowItem>,
    ) {
        self.needs_page_break |= section.starts_page && !self.is_at_start;
        let margins = self.geometry.margins;
        let whole = self.geometry.width - margins.left - margins.right;
        let gap = self.geometry.column_gap;
        let count = f64::from(section.columns);
        let place = Place {
            width: (whole - gap * (count - 1.0)) / count,
            height: self.geometry.height - margins.top - margins.bottom,
            boxed: Marks::default(),
            is_in_note: false,
            is_framed: false,
        };
        if section.columns < 2 {
            self.blocks(xml, chapter, items, &place);
            return;
        }
        let mut content = Xml::default();
        self.blocks(&mut content, chapter, items, &place);
        let mut look = Xml::default();
        look.within("style:section-properties", &[], |xml| {
            xml.leaf(
                "style:columns",
                &[
                    ("fo:column-count", &section.columns),
                    ("fo:column-gap", &length(gap)),
                ],
            );
        });
        self.wrap(xml, &look, &content);
    }

    fn wrap(&mut self, xml: &mut Xml, look: &Xml, content: &Xml) {
        if content.is_empty() {
            return;
        }
        let style = self.automatic.name("section", &[], look);
        let name = format!("Section{}", self.next_id());
        xml.within(
            "text:section",
            &[("text:style-name", &style), ("text:name", &name)],
            |xml| xml.add(content),
        );
    }

    fn next_id(&mut self) -> u32 {
        self.last_id += 1;
        self.last_id
    }

    fn note_class(&self) -> &'static str {
        match self.book.setup.note_place {
            NotePlace::EndOfChapter => "endnote",
            NotePlace::FootOfPage => "footnote",
        }
    }

    fn take_first_page(&mut self) -> Option<OpenedPage> {
        let is_at_start = std::mem::take(&mut self.is_at_start);
        let first = self.book.setup.first_page_number;
        self.opening.take().map(|master| OpenedPage {
            master,
            number: (is_at_start && first != 1).then_some(first),
        })
    }
}
