mod blocks;
mod inline;
mod lists;
mod looks;
mod pictures;
mod styles;
mod table;

use crate::ImportError;
use crate::budget::Budget;
use crate::office::archive::Archive;
use crate::office::tree::{Element, MAX_PART_BYTES};
use crate::office::word::reading::parts::{Parts, Relations};
use crate::office::word::reading::{
    KeepPicture, MAX_OFFICE_BYTES, MOST_TIME, OfficeImport, read_parts,
};
use inline::Line;
use lists::Lists;
use odist_core::{Id, StyleSheet};
use std::collections::{BTreeSet, HashMap, HashSet};
use styles::Styles;

const PASSWORD: &[u8] = b"encryption-data";

pub fn from_open_document(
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
    let manifest = archive.read("META-INF/manifest.xml", MAX_PART_BYTES)?;
    let manifest = manifest.unwrap_or_default();
    if manifest
        .windows(PASSWORD.len())
        .any(|part| part == PASSWORD)
    {
        return Err(ImportError::NotAnOfficeFile);
    }
    let mut part = |name| {
        let bytes = archive.read(name, MAX_PART_BYTES)?;
        bytes
            .map(|bytes| Element::read(&bytes, &budget))
            .transpose()
    };
    let content = part("content.xml")?.ok_or(ImportError::NotAnOfficeFile)?;
    let styles = part("styles.xml")?;
    let meta = part("meta.xml")?;
    let settings = part("settings.xml").ok().flatten();
    let body = content.within(&["office:body", "office:text"]);
    let body = body.ok_or(ImportError::NotAnOfficeFile)?;
    let mut styles = Styles::read(&content, styles.as_ref());
    styles.tabs_count_from_indent = settings.as_ref().is_none_or(tabs_count_from_indent);
    let parts = Translator::new(styles, &budget).parts(body, meta.as_ref())?;
    read_parts(&parts, &mut archive, &budget, sheet, keep_picture, link_to)
}

fn tabs_count_from_indent(settings: &Element) -> bool {
    let is_wanted = |item: &Element| item.attribute("config:name") == Some("TabsRelativeToIndent");
    let item = settings.first_within(&is_wanted);
    item.is_none_or(|item| item.text().trim() != "false")
}

struct Remark {
    id: u32,
    name: String,
    parent: Option<String>,
    is_resolved: bool,
}

struct Translator<'a> {
    styles: Styles<'a>,
    budget: &'a Budget,
    lists: Lists<'a>,
    regions: HashMap<&'a str, &'a Element>,
    ends: HashSet<&'a str>,
    out: Vec<Element>,
    line: Line,
    insertions: Vec<(&'a str, Element)>,
    formats: Vec<(&'a str, Element)>,
    deletion: Option<Element>,
    notes: [Element; 2],
    note_numbers: HashMap<&'a str, u32>,
    comments: Element,
    remarks: Vec<Remark>,
    comment_numbers: HashMap<&'a str, u32>,
    relations: Relations,
    last_id: u32,
    depth: usize,
    columns: u8,
    breaks_page: bool,
    cell_count: usize,
    box_styles: BTreeSet<String>,
}

impl<'a> Translator<'a> {
    fn new(styles: Styles<'a>, budget: &'a Budget) -> Self {
        let lists = Lists::new(&styles);
        Self {
            styles,
            budget,
            lists,
            regions: HashMap::new(),
            ends: HashSet::new(),
            out: Vec::new(),
            line: Line::default(),
            insertions: Vec::new(),
            formats: Vec::new(),
            deletion: None,
            notes: ["w:footnotes", "w:endnotes"].map(Element::named),
            note_numbers: HashMap::new(),
            comments: Element::named("w:comments"),
            remarks: Vec::new(),
            comment_numbers: HashMap::new(),
            relations: Relations::default(),
            last_id: 0,
            depth: 0,
            columns: 1,
            breaks_page: false,
            cell_count: 0,
            box_styles: BTreeSet::new(),
        }
    }

    fn next_id(&mut self) -> u32 {
        self.last_id += 1;
        self.last_id
    }

    fn parts(mut self, body: &'a Element, meta: Option<&Element>) -> Result<Parts, ImportError> {
        let changes = body.child("text:tracked-changes");
        for region in changes.into_iter().flat_map(Element::elements) {
            let id = region.attribute("text:id").or(region.attribute("xml:id"));
            if let Some(id) = id {
                self.regions.insert(id, region);
            }
        }
        self.find_ends(body);
        self.columns = self.page_columns();
        self.read_blocks(body, None)?;
        let last = self.section();
        let mut document = Element::named("w:body");
        for block in std::mem::take(&mut self.out) {
            document.add(block);
        }
        document.add(last);
        let is_tracked =
            changes.is_some_and(|changes| changes.attribute("text:track-changes") != Some("false"));
        let mut settings = Element::named("w:settings");
        if is_tracked {
            settings.add(Element::named("w:trackRevisions"));
        }
        let threads = self.threads();
        let mut styles = self.styles.write();
        self.write_box_styles(&mut styles);
        let [core, own_details] = details_of(meta);
        Ok(Parts {
            document: Element::named("w:document").holding(document),
            relations: [
                self.relations.clone(),
                self.relations.clone(),
                self.relations,
            ],
            notes: self.notes.map(Some),
            styles: Some(styles),
            settings: Some(settings),
            comments: Some(self.comments),
            threads: Some(threads),
            core: Some(core),
            own_details: Some(own_details),
            numbering: Some(self.lists.numbering),
            is_open_document: true,
            ..Parts::default()
        })
    }

    fn find_ends(&mut self, around: &'a Element) {
        for child in around.elements() {
            if &*child.name == "office:annotation-end" {
                self.ends.extend(child.attribute("office:name"));
            } else {
                self.find_ends(child);
            }
        }
    }

    fn threads(&self) -> Element {
        let ids: HashMap<&str, u32> = self
            .remarks
            .iter()
            .map(|remark| (remark.name.as_str(), remark.id))
            .collect();
        let mut threads = Element::named("w15:commentsEx");
        for remark in &self.remarks {
            let mut thread =
                Element::named("w15:commentEx").with("w15:paraId", remark.id.to_string());
            let parent = remark.parent.as_deref().and_then(|name| ids.get(name));
            if let Some(parent) = parent {
                thread = thread.with("w15:paraIdParent", parent.to_string());
            }
            if remark.is_resolved {
                thread = thread.with("w15:done", "1");
            }
            threads.add(thread);
        }
        threads
    }
}

fn details_of(meta: Option<&Element>) -> [Element; 2] {
    let mut core = Element::named("core");
    let mut own = Element::named("own");
    let Some(meta) = meta.and_then(|meta| meta.child("office:meta")) else {
        return [core, own];
    };
    if let Some(title) = meta.child("dc:title") {
        core.add(Element::of_text("dc:title", title.text()));
    }
    let author = meta.child("meta:initial-creator");
    if let Some(author) = author.or_else(|| meta.child("dc:creator")) {
        core.add(Element::of_text("dc:creator", author.text()));
    }
    for field in meta.all("meta:user-defined") {
        let name = field.attribute("meta:name").unwrap_or_default();
        let value = Element::of_text("vt:lpwstr", field.text());
        own.add(Element::named("property").with("name", name).holding(value));
    }
    [core, own]
}
