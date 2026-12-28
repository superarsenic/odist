mod blocks;
mod changes;
mod comments;
pub mod format;
mod inline;
mod lists;
pub mod parts;
mod pictures;
mod styles;
mod table;
mod usual;

use crate::budget::Budget;
use crate::office::archive::Archive;
use crate::office::tree::Element;
use crate::{ImportError, MAX_ASSET_BYTES};
use blocks::{Flow, Place, Section};
use changes::{Changes, Ends};
use comments::{Authors, Remarks};
use format::{ParagraphFormat, TextFormat};
use inline::{Field, Line};
use lists::Lists;
use odist_core::{
    CharacterStyleRef, Document, DocumentParts, Id, MAX_HEADING_LEVEL, MarkRun, Marks, Node,
    NodeKind, Picture, StyleRef, StyleSheet, Text, edit,
};
use parts::Parts;
use pictures::{BoxedText, Floating};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;
use styles::{Role, WordStyle, WordStyles, has_switch};
use usual::Usual;

pub const MAX_OFFICE_BYTES: usize = 1_000_000_000;
pub const MOST_TIME: Duration = Duration::from_secs(120);
const LINK_TO_BOOKMARK: &str = "bookmark:";
const LONGEST_DETAIL_NAME: usize = 200;
const LONGEST_DETAIL: usize = 10_000;
const DETAILS_OF_COMPANIES: [&str; 3] = ["_", "ContentTypeId", "MSIP_"];

pub struct OfficeImport {
    pub document: Document,
    pub missing_pictures: Vec<String>,
}

pub type KeepPicture<'a> = dyn FnMut(&[u8]) -> Option<Picture> + 'a;

pub fn from_word(
    bytes: &[u8],
    sheet: &StyleSheet,
    keep_picture: &mut KeepPicture,
    link_to: impl Fn(Id, Id) -> String,
) -> Result<OfficeImport, ImportError> {
    if bytes.len() > MAX_OFFICE_BYTES {
        return Err(ImportError::TooLarge);
    }
    let budget = Budget::of(MOST_TIME);
    let mut archive = Archive::open(bytes)?;
    let parts = Parts::read(&mut archive, &budget)?;
    read_parts(&parts, &mut archive, &budget, sheet, keep_picture, link_to)
}

pub fn read_parts(
    parts: &Parts,
    archive: &mut Archive,
    budget: &Budget,
    sheet: &StyleSheet,
    keep_picture: &mut KeepPicture,
    link_to: impl Fn(Id, Id) -> String,
) -> Result<OfficeImport, ImportError> {
    let styles = WordStyles::read(parts.styles.as_ref(), &parts.theme, sheet);
    let mut media = |path: &str| {
        let bytes = archive.read(path, MAX_ASSET_BYTES).ok()??;
        keep_picture(&bytes)
    };
    let body = parts.document.child("w:body");
    let body = body.ok_or(ImportError::NoContent)?;
    let mut authors = Authors::default();
    let remarks = Remarks::read(parts, &mut authors);
    let reader = Reader {
        parts,
        styles: &styles,
        sheet,
        budget,
        media: &mut media,
        lists: Lists::read(parts.numbering.as_ref()),
        usual: HashMap::new(),
        remarks,
        changes: Changes::new(authors),
        nodes: Vec::new(),
        ends: Ends::default(),
        sections: Vec::new(),
        section: 0,
        pending_break: None,
        line: Line::default(),
        fields: Vec::new(),
        contents: None,
        bookmarks: HashMap::new(),
        pending_bookmarks: Vec::new(),
        open_bookmarks: HashMap::new(),
        note_bookmarks: HashMap::new(),
        notes: Vec::new(),
        open_comments: Vec::new(),
        loose_comments: Vec::new(),
        placed_comments: HashSet::new(),
        known_media: HashMap::new(),
        floating: Vec::new(),
        boxed_text: Vec::new(),
        missing_pictures: Vec::new(),
        table_depth: 0,
        cell_count: 0,
        skips_space: false,
        skips_label: false,
        flow: Flow::default(),
        task: None,
    };
    reader.read(body, link_to)
}

pub struct Reader<'a> {
    parts: &'a Parts,
    styles: &'a WordStyles<'a>,
    sheet: &'a StyleSheet,
    budget: &'a Budget,
    media: &'a mut dyn FnMut(&str) -> Option<Picture>,
    lists: Lists,
    usual: HashMap<StyleRef, Usual>,
    remarks: Remarks,
    changes: Changes,
    nodes: Vec<Node>,
    ends: Ends,
    sections: Vec<Section>,
    section: usize,
    pending_break: Option<odist_core::ParagraphBreak>,
    line: Line,
    fields: Vec<Field>,
    contents: Option<Node>,
    bookmarks: HashMap<String, Id>,
    pending_bookmarks: Vec<String>,
    open_bookmarks: HashMap<String, String>,
    note_bookmarks: HashMap<String, Id>,
    notes: Vec<Noted>,
    open_comments: Vec<Id>,
    loose_comments: Vec<Id>,
    placed_comments: HashSet<Id>,
    known_media: HashMap<String, Option<Picture>>,
    floating: Vec<Floating>,
    boxed_text: Vec<BoxedText<'a>>,
    missing_pictures: Vec<String>,
    table_depth: usize,
    cell_count: usize,
    skips_space: bool,
    skips_label: bool,
    flow: Flow,
    task: Option<bool>,
}

struct Noted {
    id: Id,
    kind: usize,
    number: String,
}

pub struct Shape<'a> {
    pub word: &'a WordStyle,
    pub style: StyleRef,
    pub format: ParagraphFormat,
    pub list: Option<(u32, u8)>,
}

pub struct RunFormat {
    pub shown: TextFormat,
    pub style: Option<CharacterStyleRef>,
}

impl<'a> Reader<'a> {
    fn read(
        mut self,
        body: &'a Element,
        link_to: impl Fn(Id, Id) -> String,
    ) -> Result<OfficeImport, ImportError> {
        self.find_sections(body);
        self.find_usual(body)?;
        let place = Place::of_body();
        self.read_blocks(body, &place)?;
        if self
            .nodes
            .iter()
            .all(|node| node.text_length() == 0 && node.kind == NodeKind::Paragraph)
        {
            return Err(ImportError::NoContent);
        }
        self.read_notes()?;
        self.settle_bookmarks();
        self.ends.settle(&mut self.nodes);
        let id = Id::generate();
        for node in &mut self.nodes {
            link_bookmarks(node, |name| {
                let place = self.bookmarks.get(name)?;
                Some(link_to(id, *place))
            });
        }
        let used: HashSet<Id> = self.placed_comments;
        let mut annotations = self.remarks.placed(|id| used.contains(&id));
        annotations.extend(self.changes.finish());
        let mut parts = DocumentParts::in_order(id, self.nodes);
        parts.annotations = annotations;
        parts.details = details_of(self.parts).into_iter().collect();
        Ok(OfficeImport {
            document: Document::from_parts(parts)?,
            missing_pictures: self.missing_pictures,
        })
    }

    fn read_notes(&mut self) -> Result<(), ImportError> {
        if self.notes.is_empty() {
            return Ok(());
        }
        let holder = Node::container(NodeKind::Notes);
        let holder_id = holder.id;
        self.nodes.push(holder);
        let parts = self.parts;
        for noted in std::mem::take(&mut self.notes) {
            let mut note = Node::container(NodeKind::Footnote).inside(holder_id);
            note.id = noted.id;
            self.nodes.push(note);
            let before = self.nodes.len();
            let written = parts.notes.get(noted.kind).and_then(Option::as_ref);
            let written = written.and_then(|notes| {
                let mut notes = notes.elements();
                notes.find(|note| note.attribute("w:id") == Some(&noted.number))
            });
            if let Some(written) = written {
                let place = Place::of_note(noted.id, noted.kind + 1);
                self.skips_space = false;
                self.read_container(written, &place)?;
            }
            if self.nodes.len() == before {
                let empty = Node::paragraph(Text::default()).styled(StyleRef::Footnote);
                self.nodes.push(empty.inside(noted.id));
            }
        }
        Ok(())
    }

    fn settle_bookmarks(&mut self) {
        if let Some(last) = self
            .nodes
            .iter()
            .rfind(|node| node.kind == NodeKind::Paragraph)
        {
            for name in std::mem::take(&mut self.pending_bookmarks) {
                self.bookmarks.entry(name).or_insert(last.id);
            }
        }
    }

    fn shape_of(&self, paragraph: &'a Element, is_in_note: bool) -> Shape<'a> {
        let properties = paragraph.child("w:pPr");
        let id = properties.and_then(|all| all.child("w:pStyle")?.attribute("w:val"));
        let word = self.styles.paragraph(id);
        let own = ParagraphFormat::read(properties);
        let mut format = word.paragraph.beneath(&own);
        let list = format.list.filter(|list| *list != 0).map(|list| {
            let of_style = id.and_then(|id| self.lists.level_of_style(list, id));
            let level = own.level.or(of_style).or(format.level).unwrap_or(0);
            (list, level.min(odist_core::LIST_LEVEL_COUNT - 1))
        });
        if let Some(level) = list.and_then(|(list, level)| self.lists.level(list, level)) {
            format = if own.list.is_some() {
                word.paragraph.beneath(&level.paragraph).beneath(&own)
            } else {
                level.paragraph.beneath(&format)
            };
        }
        let style = match word.style {
            StyleRef::Body if is_in_note => StyleRef::Footnote,
            StyleRef::Body if self.parts.is_open_document => own
                .outline
                .filter(|level| *level < MAX_HEADING_LEVEL)
                .map_or(StyleRef::Body, |level| StyleRef::Heading(level + 1)),
            style => style,
        };
        Shape {
            word,
            style,
            format,
            list,
        }
    }

    fn text_format(&self, properties: Option<&Element>, shape: &Shape) -> RunFormat {
        let own = TextFormat::read(properties, &self.parts.theme);
        let named = properties.and_then(|all| all.child("w:rStyle")?.attribute("w:val"));
        let named = named.and_then(|id| self.styles.character(id));
        let mut shown = self.styles.defaults.beneath(&shape.word.text);
        if let Some(named) = named
            && named.character.is_none()
            && named.role != Role::Hyperlink
        {
            shown = if self.parts.is_open_document {
                shown.beneath(&named.text)
            } else {
                shown.beneath_style(&named.text)
            };
        }
        RunFormat {
            shown: shown.beneath(&own),
            style: named.and_then(|named| named.character),
        }
    }
}

fn link_bookmarks(node: &mut Node, place_of: impl Fn(&str) -> Option<String>) {
    let Some(text) = node.text() else {
        return;
    };
    let is_open = |run: &MarkRun| {
        let link = run.marks.link.as_deref();
        link.is_some_and(|link| link.starts_with(LINK_TO_BOOKMARK))
    };
    if !text.runs().iter().any(is_open) {
        return;
    }
    let runs = text.runs().iter().map(|run| {
        let link = run.marks.link.as_deref();
        let name = link.and_then(|link| link.strip_prefix(LINK_TO_BOOKMARK));
        MarkRun {
            length: run.length,
            marks: match name {
                Some(name) => Marks {
                    link: place_of(name).map(Arc::from),
                    ..run.marks.clone()
                },
                None => run.marks.clone(),
            },
        }
    });
    if let Some(text) = Text::from_runs(text.as_str(), runs.collect()) {
        node.content = odist_core::Content::Text(text);
    }
}

fn details_of(parts: &Parts) -> BTreeMap<String, Value> {
    let mut details = BTreeMap::new();
    let mut add = |name: String, value: String| {
        let value = value.split_whitespace().collect::<Vec<_>>().join(" ");
        let has_room = name.len() <= LONGEST_DETAIL_NAME && value.len() <= LONGEST_DETAIL;
        if has_room && !value.is_empty() {
            details.insert(name, value.into());
        }
    };
    if let Some(core) = &parts.core {
        for (element, name) in [("dc:title", "title"), ("dc:creator", "author")] {
            if let Some(value) = core.child(element) {
                add(name.to_owned(), value.text());
            }
        }
    }
    for own in parts.own_details.iter().flat_map(Element::elements) {
        let name = own.attribute("name").unwrap_or_default().trim();
        let is_of_company = DETAILS_OF_COMPANIES
            .iter()
            .any(|start| name.starts_with(start));
        if let Some(value) = own
            .child("vt:lpwstr")
            .filter(|_| !name.is_empty() && !is_of_company)
        {
            add(format!("custom/{name}"), value.text());
        }
    }
    if has_switch(parts.settings.as_ref(), "w:trackRevisions") {
        details.insert(edit::TRACKED.to_owned(), true.into());
    }
    details
}
