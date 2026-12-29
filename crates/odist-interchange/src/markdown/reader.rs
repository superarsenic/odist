use super::MarkdownImport;
use super::autolink::with_autolinks;
use super::entities::with_entities;
use super::html::{HtmlPart, Tag, code_marks, parts_of};
use super::notes::{DefinedNote, placed};
use super::paragraph::{OpenParagraph, is_blank, pictures_alone, trimmed};
use super::vault_note::{
    CalloutHead, OpenVault, VAULT_SYNTAX, VaultNote, callout_head, note_once, shown_target,
    split_width,
};
use crate::link::external;
use crate::{ImagePath, ImportError, Picture, without_percent_signs};
use odist_core::{
    Alignment, BlockPicture, Document, DocumentParts, Id, InlineObject, LINE_BREAK,
    LIST_LEVEL_COUNT, ListItem, ListKind, Look, MAX_CONTAINER_DEPTH, Marks, Node, NodeKind,
    StyleRef, Text, attribute,
};
use pulldown_cmark::{
    Alignment as ColumnAlignment, BlockQuoteKind, CodeBlockKind, Event, LinkType, Options, Parser,
    Tag as MarkdownTag, TagEnd,
};
use std::collections::HashMap;
use std::sync::Arc;

const MOST_OPEN_CONTAINERS: usize = MAX_CONTAINER_DEPTH / 2;
const MOST_ACTIVE_MARKS: usize = 100;
const DEEPEST_INDENTED_TEXT: usize = 8;
const HEADER: &str = "header";
const PIXELS_OF_A_LINE: u32 = 700;

type ImageFinder<'a> = &'a mut dyn FnMut(&ImagePath) -> Option<Picture>;

#[derive(Clone, Copy)]
struct OpenList {
    kind: ListKind,
    next_start: u64,
}

#[derive(Default)]
struct Surroundings {
    parent: Option<Id>,
    paragraph: StyleRef,
    alignment: Alignment,
    lists: Vec<OpenList>,
    item: Option<ListItem>,
    quotes: usize,
    holds_blocks: bool,
}

#[derive(PartialEq, Eq)]
enum MarkSource {
    Emphasis,
    Strong,
    Strikethrough,
    Link,
    Html(String),
}

struct ActiveMark {
    source: MarkSource,
    marks: Marks,
}

struct OpenImage {
    address: String,
    description: String,
}

struct OpenCode {
    text: String,
    is_indented: bool,
}

#[derive(Default)]
struct OpenTable {
    id: Option<Id>,
    row: Option<Id>,
    alignments: Vec<ColumnAlignment>,
    column: usize,
}

pub struct Reader<'a> {
    find_image: ImageFinder<'a>,
    body: Vec<Node>,
    defined_notes: Vec<DefinedNote>,
    open_notes: Vec<usize>,
    references: Vec<(String, Id)>,
    around: Surroundings,
    outer: Vec<Surroundings>,
    callouts_are_quotes: Vec<bool>,
    last_items: HashMap<Option<Id>, ListItem>,
    table: OpenTable,
    paragraph: Option<OpenParagraph>,
    active: Vec<ActiveMark>,
    images: Vec<OpenImage>,
    missing_images: Vec<String>,
    html: String,
    is_in_html_block: bool,
    code: Option<OpenCode>,
    quotes_are_callouts: Vec<bool>,
    vault: Option<OpenVault<'a>>,
}

impl<'a> Reader<'a> {
    pub fn in_vault(find_image: ImageFinder<'a>, vault: OpenVault<'a>) -> Self {
        Self {
            vault: Some(vault),
            ..Self::new(find_image)
        }
    }

    pub fn new(find_image: ImageFinder<'a>) -> Self {
        Self {
            find_image,
            body: Vec::new(),
            defined_notes: Vec::new(),
            open_notes: Vec::new(),
            references: Vec::new(),
            around: Surroundings::default(),
            outer: Vec::new(),
            callouts_are_quotes: Vec::new(),
            last_items: HashMap::new(),
            table: OpenTable::default(),
            paragraph: None,
            active: Vec::new(),
            images: Vec::new(),
            missing_images: Vec::new(),
            html: String::new(),
            is_in_html_block: false,
            code: None,
            quotes_are_callouts: Vec::new(),
            vault: None,
        }
    }

    pub fn read(&mut self, text: &str, depth: usize) {
        let options = Options::ENABLE_TABLES
            | Options::ENABLE_FOOTNOTES
            | Options::ENABLE_STRIKETHROUGH
            | Options::ENABLE_TASKLISTS
            | Options::ENABLE_GFM;
        let options = match self.vault {
            Some(_) => options | VAULT_SYNTAX,
            None => options,
        };
        if let Some(vault) = &mut self.vault {
            vault.title = 0..0;
        }
        for (event, place) in Parser::new_ext(text, options).into_offset_iter() {
            if self.vault.is_some() {
                let quote = text.get(place.clone()).unwrap_or_default();
                self.follow_in_vault(event, quote, place.start, depth);
            } else {
                self.follow(event, depth);
            }
        }
        self.flush_html();
        self.close_paragraph();
    }

    pub fn finish(mut self, tags: &[&str]) -> Result<MarkdownImport, ImportError> {
        let (unused, notes) = placed(&self.references, self.defined_notes)?;
        self.body.extend(unused);
        let last_block = self.body.iter().rfind(|node| !node.is_container());
        let holder = last_block.and_then(|block| block.parent);
        let ends_in_a_table = holder.is_some_and(|holder| {
            let mut found = self.body.iter().rev();
            found.any(|node| node.id == holder && node.kind == NodeKind::Cell)
        });
        if self.body.is_empty() || ends_in_a_table {
            self.body.push(Node::paragraph(Text::default()));
        }
        self.body.extend(notes);
        let mut parts = DocumentParts::in_order(Id::generate(), self.body);
        if !tags.is_empty() {
            parts.details = parts.details.with(attribute::TAGS, Some(tags.into()));
        }
        Ok(MarkdownImport {
            document: Document::from_parts(parts)?,
            missing_images: self.missing_images,
        })
    }

    pub fn finish_note(mut self, tags: &[&str]) -> Result<VaultNote, ImportError> {
        let vault = self.vault.take();
        let missing = std::mem::take(&mut self.missing_images);
        let document = self.finish(tags)?.document;
        let (mut left_out, places) = vault
            .map(|vault| (vault.left_out, vault.places))
            .unwrap_or_default();
        for file in missing.iter().filter(|file| external(file).is_none()) {
            note_once(&mut left_out.files, file);
        }
        Ok(VaultNote {
            document,
            places,
            left_out,
        })
    }

    fn follow_in_vault(&mut self, event: Event, quote: &str, start: usize, depth: usize) {
        let Some(vault) = &mut self.vault else {
            return;
        };
        let is_paragraph = matches!(
            event,
            Event::Start(MarkdownTag::Paragraph) | Event::End(TagEnd::Paragraph)
        );
        if start > vault.title.start && start < vault.title.end && !is_paragraph {
            return;
        }
        match event {
            Event::Text(_) | Event::Code(_) if vault.hides_text => {}
            Event::Start(MarkdownTag::BlockQuote(None)) => match callout_head(quote) {
                Some(head) => {
                    vault.title = start..start + head.length;
                    self.quotes_are_callouts.push(true);
                    self.flush_html();
                    self.enter_titled_callout(head);
                }
                None => {
                    self.quotes_are_callouts.push(false);
                    self.follow(event, depth);
                }
            },
            Event::End(TagEnd::BlockQuote(None)) => {
                self.flush_html();
                if self.quotes_are_callouts.pop() == Some(true) {
                    self.leave_callout();
                } else {
                    self.leave_quote();
                }
            }
            Event::SoftBreak if !vault.joins_lines && self.images.is_empty() => {
                self.follow(Event::HardBreak, depth);
            }
            Event::InlineMath(formula) => {
                vault.left_out.formulas += 1;
                self.follow(Event::Text(format!("${formula}$").into()), depth);
            }
            Event::DisplayMath(formula) => {
                vault.left_out.formulas += 1;
                let formula = formula.replace('\n', &LINE_BREAK.to_string());
                self.follow(Event::Text(format!("$${formula}$$").into()), depth);
            }
            Event::Start(MarkdownTag::Link {
                link_type: LinkType::WikiLink { has_pothole },
                dest_url,
                ..
            }) => {
                let address = dest_url.trim_end_matches('\\');
                let marks = self.marks_of_note(address);
                self.flush_html();
                self.activate(MarkSource::Link, marks);
                if !has_pothole {
                    self.append(&shown_target(address));
                    self.hide_text(true);
                }
            }
            Event::Start(MarkdownTag::Link { dest_url, .. })
                if external(&dest_url).is_none() && !dest_url.contains('@') =>
            {
                let marks = self.marks_of_note(&dest_url);
                self.flush_html();
                self.activate(MarkSource::Link, marks);
            }
            Event::Start(MarkdownTag::Image {
                link_type: LinkType::WikiLink { has_pothole },
                dest_url,
                ..
            }) => {
                self.hide_text(!has_pothole);
                self.flush_html();
                self.images.push(OpenImage {
                    address: dest_url.trim_end_matches('\\').to_owned(),
                    description: String::new(),
                });
            }
            Event::End(TagEnd::Link | TagEnd::Image) => {
                self.hide_text(false);
                self.follow(event, depth);
            }
            Event::Start(MarkdownTag::CodeBlock(CodeBlockKind::Fenced(ref language))) => {
                vault.left_out.note_code(language);
                self.follow(event, depth);
            }
            event => self.follow(event, depth),
        }
    }

    fn hide_text(&mut self, hides_text: bool) {
        if let Some(vault) = &mut self.vault {
            vault.hides_text = hides_text;
        }
    }

    fn marks_of_note(&mut self, address: &str) -> Marks {
        let link = self.vault.as_mut().and_then(|open| {
            let note = open.vault.note(address);
            let note = note.or_else(|| open.vault.note(&without_percent_signs(address)?));
            if note.is_none() {
                note_once(&mut open.left_out.links, address);
            }
            note
        });
        Marks {
            link,
            ..Marks::default()
        }
    }

    fn enter_titled_callout(&mut self, head: CalloutHead) {
        self.open_callout(head.kind, head.title.as_deref());
    }

    fn follow(&mut self, event: Event, depth: usize) {
        if let Event::Html(html) | Event::InlineHtml(html) = &event {
            self.html.push_str(html);
            return;
        }
        self.flush_html();
        match event {
            Event::Start(tag) => self.enter(tag),
            Event::End(tag) => self.leave(tag, depth),
            Event::Text(text) => match &mut self.code {
                Some(code) => code.text.push_str(&text),
                None => self.append(&text),
            },
            Event::Code(code) => self.append_marked(&code, code_marks()),
            Event::SoftBreak => self.append(" "),
            Event::HardBreak => self.append(&LINE_BREAK.to_string()),
            Event::Rule => self.add_line(),
            Event::TaskListMarker(is_checked) => self.turn_item_into_task(is_checked),
            Event::FootnoteReference(label) => self.refer_to_note(&label),
            Event::Html(_) | Event::InlineHtml(_) => {}
            Event::InlineMath(text) | Event::DisplayMath(text) => self.append(&text),
        }
    }

    fn enter(&mut self, tag: MarkdownTag) {
        match tag {
            MarkdownTag::Paragraph => self.close_paragraph(),
            MarkdownTag::Heading { level, .. } => {
                self.close_paragraph();
                self.open(StyleRef::heading(level as u8));
            }
            MarkdownTag::BlockQuote(None) => {
                self.close_paragraph();
                self.around.quotes += 1;
            }
            MarkdownTag::BlockQuote(Some(kind)) => self.enter_callout(kind),
            MarkdownTag::CodeBlock(kind) => {
                self.close_paragraph();
                self.code = Some(OpenCode {
                    text: String::new(),
                    is_indented: kind == CodeBlockKind::Indented,
                });
            }
            MarkdownTag::HtmlBlock => {
                self.close_paragraph();
                self.is_in_html_block = true;
            }
            MarkdownTag::List(start) => {
                self.close_paragraph();
                self.place_waiting_item();
                self.around.lists.push(OpenList {
                    kind: start.map_or(ListKind::Bullet, |_| ListKind::Number),
                    next_start: start.unwrap_or(0),
                });
            }
            MarkdownTag::Item => self.enter_item(),
            MarkdownTag::FootnoteDefinition(label) => self.enter_note(&label),
            MarkdownTag::Table(alignments) => self.enter_table(alignments),
            MarkdownTag::TableHead => self.enter_row(true),
            MarkdownTag::TableRow => self.enter_row(false),
            MarkdownTag::TableCell => self.enter_cell(),
            MarkdownTag::Emphasis => self.activate(MarkSource::Emphasis, Marks::of(Look::ITALIC)),
            MarkdownTag::Strong => self.activate(MarkSource::Strong, Marks::of(Look::BOLD)),
            MarkdownTag::Strikethrough => {
                self.activate(MarkSource::Strikethrough, Marks::of(Look::STRIKETHROUGH));
            }
            MarkdownTag::Link {
                link_type,
                dest_url,
                ..
            } => {
                let is_mail = link_type == LinkType::Email;
                let scheme = if is_mail { "mailto:" } else { "" };
                let address = format!("{scheme}{dest_url}");
                self.activate(MarkSource::Link, linked(&address));
            }
            MarkdownTag::Image { dest_url, .. } => self.images.push(OpenImage {
                address: dest_url.into_string(),
                description: String::new(),
            }),
            _ => {}
        }
    }

    fn leave(&mut self, tag: TagEnd, depth: usize) {
        match tag {
            TagEnd::Paragraph | TagEnd::Heading(_) => self.close_paragraph(),
            TagEnd::BlockQuote(None) => self.leave_quote(),
            TagEnd::BlockQuote(Some(_)) => self.leave_callout(),
            TagEnd::CodeBlock => self.leave_code_block(depth),
            TagEnd::HtmlBlock => {
                self.close_paragraph();
                self.is_in_html_block = false;
            }
            TagEnd::List(_) => {
                self.around.lists.pop();
            }
            TagEnd::Item => {
                self.close_paragraph();
                self.place_waiting_item();
            }
            TagEnd::FootnoteDefinition => {
                self.leave_container();
                self.open_notes.pop();
            }
            TagEnd::TableCell => self.leave_container(),
            TagEnd::Emphasis => self.deactivate(&MarkSource::Emphasis),
            TagEnd::Strong => self.deactivate(&MarkSource::Strong),
            TagEnd::Strikethrough => self.deactivate(&MarkSource::Strikethrough),
            TagEnd::Link => self.deactivate(&MarkSource::Link),
            TagEnd::Image => self.leave_image(),
            _ => {}
        }
    }

    fn add(&mut self, node: Node) {
        self.around.holds_blocks = true;
        let note = self.open_notes.last();
        match note.and_then(|note| self.defined_notes.get_mut(*note)) {
            Some(note) => note.nodes.push(node),
            None => self.body.push(node),
        }
    }

    fn add_container(&mut self, node: Node) -> Id {
        let id = node.id;
        self.add(node);
        id
    }

    fn enter_container(&mut self, around: Surroundings) {
        self.outer.push(std::mem::replace(&mut self.around, around));
    }

    fn leave_container(&mut self) {
        self.close_paragraph();
        if !self.around.holds_blocks {
            let empty = Node::paragraph(Text::default()).styled(self.around.paragraph);
            self.add(empty.inside(self.around.parent));
        }
        if let Some(outer) = self.outer.pop() {
            self.around = outer;
        }
    }

    fn leave_callout(&mut self) {
        match self.callouts_are_quotes.pop() {
            Some(true) => self.leave_quote(),
            _ => self.leave_container(),
        }
    }

    fn enter_callout(&mut self, kind: BlockQuoteKind) {
        let (kind, title) = match kind {
            BlockQuoteKind::Note => ("note", None),
            BlockQuoteKind::Tip => ("tip", None),
            BlockQuoteKind::Warning => ("warning", None),
            BlockQuoteKind::Important => ("note", Some("Important")),
            BlockQuoteKind::Caution => ("warning", Some("Caution")),
        };
        self.open_callout(kind, title);
    }

    fn open_callout(&mut self, kind: &str, title: Option<&str>) {
        self.close_paragraph();
        let is_quote = self.outer.len() + 1 >= MOST_OPEN_CONTAINERS;
        self.callouts_are_quotes.push(is_quote);
        if is_quote {
            self.around.quotes += 1;
            return;
        }
        self.place_waiting_item();
        let mut callout = Node::container(NodeKind::Callout).inside(self.around.parent);
        let attributes = callout.attributes;
        callout.attributes = attributes
            .with(attribute::CALLOUT_KIND, Some(kind.into()))
            .with(attribute::CALLOUT_TITLE, title.map(Into::into));
        let parent = Some(self.add_container(callout));
        self.enter_container(Surroundings {
            parent,
            ..Surroundings::default()
        });
    }

    fn leave_quote(&mut self) {
        self.close_paragraph();
        self.around.quotes = self.around.quotes.saturating_sub(1);
    }

    fn enter_note(&mut self, label: &str) {
        self.close_paragraph();
        let id = Id::generate();
        self.open_notes.push(self.defined_notes.len());
        self.defined_notes.push(DefinedNote {
            label: label.to_lowercase(),
            id,
            nodes: Vec::new(),
        });
        self.enter_container(Surroundings {
            parent: Some(id),
            paragraph: StyleRef::Footnote,
            ..Surroundings::default()
        });
    }

    fn refer_to_note(&mut self, label: &str) {
        if self.images.is_empty() && self.open_notes.is_empty() {
            let id = Id::generate();
            self.references.push((label.to_lowercase(), id));
            self.append_object(InlineObject::footnote_mark(id));
        }
    }

    fn enter_table(&mut self, alignments: Vec<ColumnAlignment>) {
        self.close_paragraph();
        self.place_waiting_item();
        let table = Node::container(NodeKind::Table).inside(self.around.parent);
        self.table = OpenTable {
            id: Some(self.add_container(table)),
            alignments,
            ..OpenTable::default()
        };
    }

    fn enter_row(&mut self, is_header: bool) {
        let mut row = Node::container(NodeKind::Row).inside(self.table.id);
        row.attributes = row
            .attributes
            .with(HEADER, is_header.then(|| "true".into()));
        self.table.row = Some(self.add_container(row));
        self.table.column = 0;
    }

    fn enter_cell(&mut self) {
        let cell = Node::container(NodeKind::Cell).inside(self.table.row);
        let alignment = match self.table.alignments.get(self.table.column) {
            Some(ColumnAlignment::Center) => Alignment::Center,
            Some(ColumnAlignment::Right) => Alignment::End,
            _ => Alignment::Start,
        };
        self.table.column += 1;
        let parent = Some(self.add_container(cell));
        self.enter_container(Surroundings {
            parent,
            alignment,
            ..Surroundings::default()
        });
    }

    fn level(&self) -> u8 {
        let deepest = usize::from(LIST_LEVEL_COUNT);
        let level = self.around.lists.len().clamp(1, deepest) - 1;
        u8::try_from(level).unwrap_or(0)
    }

    fn enter_item(&mut self) {
        self.close_paragraph();
        let level = self.level();
        let before = self.last_items.get(&self.around.parent).copied();
        let Some(list) = self.around.lists.last_mut() else {
            return;
        };
        let mut item = ListItem::new(list.kind, level);
        if item.kind == ListKind::Number {
            let would_continue = before.is_some_and(|before| before.level >= level);
            let start = std::mem::take(&mut list.next_start);
            if start > 1 || (start == 1 && would_continue) {
                item.start = Some(u16::try_from(start).unwrap_or(u16::MAX));
            }
        }
        self.around.item = Some(item);
    }

    fn turn_item_into_task(&mut self, checked: bool) {
        let Some(item) = &mut self.around.item else {
            return;
        };
        if let (Some(start), Some(list)) = (item.start, self.around.lists.last_mut()) {
            list.next_start = start.into();
        }
        *item = ListItem {
            checked,
            ..ListItem::new(ListKind::Task, item.level)
        };
    }

    fn place_waiting_item(&mut self) {
        if self.around.item.is_some() {
            self.open(self.paragraph_style());
            self.close_paragraph();
        }
    }

    fn paragraph_style(&self) -> StyleRef {
        match self.around.paragraph {
            StyleRef::Body if self.around.quotes > 0 => StyleRef::Quote,
            style => style,
        }
    }

    fn open(&mut self, style: StyleRef) {
        let continuation = ListItem::new(ListKind::Continuation, self.level());
        let is_in_a_list = !self.around.lists.is_empty();
        let item = self.around.item.take();
        let item = is_in_a_list.then(|| item.unwrap_or(continuation));
        let mut node = Node::paragraph(Text::default())
            .styled(style)
            .inside(self.around.parent);
        node.attributes = node
            .attributes
            .with(attribute::ALIGNMENT, self.around.alignment.to_attribute())
            .with(attribute::LIST, item.map(ListItem::to_attribute));
        self.paragraph = Some(OpenParagraph::new(node));
    }

    fn open_paragraph(&mut self) -> Option<&mut OpenParagraph> {
        if self.paragraph.is_none() {
            self.open(self.paragraph_style());
        }
        self.paragraph.as_mut()
    }

    fn current_marks(&self) -> Marks {
        let active = self.active.iter().map(|active| &active.marks);
        active.fold(Marks::default(), |marks, added| Marks {
            look: marks.look | added.look,
            style: added.style.or(marks.style),
            link: added.link.clone().or(marks.link),
            ..Marks::default()
        })
    }

    fn activate(&mut self, source: MarkSource, marks: Marks) {
        if self.active.len() < MOST_ACTIVE_MARKS {
            self.active.push(ActiveMark { source, marks });
        }
    }

    fn deactivate(&mut self, source: &MarkSource) {
        let last = self.active.iter().rposition(|mark| mark.source == *source);
        if let Some(index) = last {
            self.active.remove(index);
        }
    }

    fn append(&mut self, text: &str) {
        self.append_marked(text, Marks::default());
    }

    fn append_marked(&mut self, text: &str, own: Marks) {
        if let Some(image) = self.images.first_mut() {
            image.description.push_str(text);
            return;
        }
        let current = self.current_marks();
        let marks = Marks {
            style: own.style.or(current.style),
            link: own.link.or(current.link),
            ..current
        };
        if let Some(paragraph) = self.open_paragraph() {
            paragraph.append(text, &marks);
        }
    }

    fn append_object(&mut self, object: InlineObject) {
        let marks = Marks {
            object: Some(Arc::new(object)),
            ..self.current_marks()
        };
        if let Some(paragraph) = self.open_paragraph() {
            paragraph.append_object(&marks);
        }
    }

    fn leave_image(&mut self) {
        if self.images.len() > 1 {
            self.images.pop();
        } else if let Some(image) = self.images.pop() {
            self.place_image(image);
        }
    }

    fn place_image(&mut self, image: OpenImage) {
        if self.vault.is_some() && external(&image.address).is_none() {
            self.place_embedded(&image);
            return;
        }
        let web = linked(&image.address);
        let found = match web.link {
            Some(_) => None,
            None => {
                let mut paths = ImagePath::from_address(&image.address);
                paths.find_map(|path| (self.find_image)(&path).filter(Picture::is_valid))
            }
        };
        if let Some(picture) = found {
            let description = image.description;
            let picture = Picture {
                description,
                ..picture
            };
            self.append_object(picture.to_object());
            return;
        }
        let file_name = image.address.rsplit(['/', '\\']).next();
        let shown = if image.description.is_empty() {
            file_name.unwrap_or_default()
        } else {
            &image.description
        };
        self.append_marked(shown, web);
        self.missing_images.push(image.address);
    }

    fn place_embedded(&mut self, image: &OpenImage) {
        let Some(open) = &mut self.vault else {
            return;
        };
        let (description, width) = split_width(&image.description);
        let address = image.address.as_str();
        let decoded = without_percent_signs(address);
        let decoded = decoded.as_deref().unwrap_or(address);
        let vault = &mut open.vault;
        let picture = vault.picture(address).or_else(|| vault.picture(decoded));
        if let Some(picture) = picture.filter(Picture::is_valid) {
            open.widths.push(width);
            let description = description.to_owned();
            let picture = Picture {
                description,
                ..picture
            };
            self.append_object(picture.to_object());
            return;
        }
        let link = vault.note(address).or_else(|| vault.note(decoded));
        let list = if link.is_some() {
            &mut open.left_out.embeds
        } else {
            &mut open.left_out.files
        };
        note_once(list, decoded);
        let shown = if description.is_empty() {
            shown_target(decoded)
        } else {
            description.to_owned()
        };
        let marks = Marks {
            link,
            ..Marks::default()
        };
        self.append_marked(&shown, marks);
    }

    fn last_block(&self) -> Option<Id> {
        let note = self.open_notes.last();
        let note = note.and_then(|note| self.defined_notes.get(*note));
        let nodes = note.map_or(&self.body, |note| &note.nodes);
        nodes
            .iter()
            .rfind(|node| !node.is_container())
            .map(|node| node.id)
    }

    fn add_line(&mut self) {
        self.close_paragraph();
        self.last_items.remove(&self.around.parent);
        let line = Node::horizontal_line().inside(self.around.parent);
        self.add(match self.paragraph_style() {
            style @ (StyleRef::Quote | StyleRef::Footnote) => line.styled(style),
            _ => line,
        });
    }

    fn leave_code_block(&mut self, depth: usize) {
        let Some(code) = self.code.take() else {
            return;
        };
        if code.is_indented && depth < DEEPEST_INDENTED_TEXT {
            self.read(&without_indent(&code.text), depth + 1);
            return;
        }
        let marks = if code.is_indented {
            Marks::default()
        } else {
            code_marks()
        };
        let lines = code.text.trim_end_matches('\n');
        self.open(self.paragraph_style());
        self.append_marked(&lines.replace('\n', &LINE_BREAK.to_string()), marks);
        self.finish_paragraph(false);
    }

    fn close_paragraph(&mut self) {
        self.finish_paragraph(true);
    }

    fn finish_paragraph(&mut self, trims: bool) {
        let Some(paragraph) = self.paragraph.take() else {
            return;
        };
        self.active
            .retain(|active| !matches!(active.source, MarkSource::Html(_)));
        let node = paragraph.node.clone();
        let text = paragraph.into_text();
        let text = if trims { trimmed(text) } else { text };
        let before = self.last_block();
        let mut widths = Vec::new();
        let text = match &mut self.vault {
            Some(vault) if trims => {
                widths = std::mem::take(&mut vault.widths);
                vault.finished(text, node.id, before)
            }
            _ => text,
        };
        let list = node.list();
        let is_item = list.is_some_and(|item| item.kind != ListKind::Continuation);
        if text.is_empty() && !is_item {
            return;
        }
        match list {
            Some(item) => self.last_items.insert(node.parent, item),
            None => self.last_items.remove(&node.parent),
        };
        let pictures = pictures_alone(&text);
        if pictures.is_empty() || list.is_some() {
            let text = with_autolinks(text);
            self.add(Node {
                content: odist_core::Content::Text(text),
                ..node
            });
            return;
        }
        let widths = widths.into_iter().chain(std::iter::repeat(None));
        for (picture, width) in pictures.into_iter().zip(widths) {
            let mut block = block_of(picture, width).inside(node.parent);
            let alignment = node.attributes.get(attribute::ALIGNMENT).cloned();
            block.attributes = block.attributes.with(attribute::ALIGNMENT, alignment);
            self.add(block);
        }
    }

    fn flush_html(&mut self) {
        let html = std::mem::take(&mut self.html);
        if let Some(vault) = &mut self.vault {
            vault.left_out.note_html(&html);
        }
        for part in parts_of(&html) {
            match part {
                HtmlPart::Text(text) => self.append_html_text(text),
                HtmlPart::Tag(tag) => self.apply_tag(tag),
            }
        }
    }

    fn append_html_text(&mut self, text: &str) {
        let paragraph = self.paragraph.as_ref();
        let mut is_after_blank = paragraph.is_none_or(OpenParagraph::ends_with_space);
        let mut collapsed = String::with_capacity(text.len());
        for letter in with_entities(text).chars() {
            let is_gap = is_blank(letter) || matches!(letter, '\n' | '\r');
            if !is_gap {
                collapsed.push(letter);
            } else if !is_after_blank {
                collapsed.push(' ');
            }
            is_after_blank = is_gap;
        }
        if !collapsed.is_empty() {
            self.append(&collapsed);
        }
    }

    fn apply_tag(&mut self, tag: Tag) {
        match (tag.name.as_str(), tag.marks()) {
            ("br", _) => self.append(&LINE_BREAK.to_string()),
            ("img", _) if self.images.is_empty() => self.place_image(OpenImage {
                address: tag.attribute("src"),
                description: tag.attribute("alt"),
            }),
            ("img", _) => {}
            _ if tag.is_closing && tag.is_within_text() => {
                self.deactivate(&MarkSource::Html(tag.name));
            }
            ("a", _) => {
                let marks = linked(&tag.attribute("href"));
                self.activate(MarkSource::Html(tag.name), marks);
            }
            (_, Some(marks)) => self.activate(MarkSource::Html(tag.name), marks),
            _ if !tag.is_within_text() && self.is_in_html_block => self.close_paragraph(),
            _ => {}
        }
    }
}

fn block_of(picture: Picture, width: Option<u32>) -> Node {
    let smallest = u32::from(BlockPicture::SMALLEST_WIDTH);
    let full = u32::from(BlockPicture::FULL_WIDTH);
    let percent = |width: u32| {
        let percent = width.saturating_mul(100) / PIXELS_OF_A_LINE;
        u16::try_from(percent.clamp(smallest, full)).unwrap_or(BlockPicture::FULL_WIDTH)
    };
    let block = BlockPicture {
        picture,
        width_percent: width.map(percent),
    };
    block.to_node()
}

fn linked(address: &str) -> Marks {
    Marks {
        link: external(address),
        ..Marks::default()
    }
}

fn without_indent(text: &str) -> String {
    let indent_of = |line: &str| line.len() - line.trim_start_matches([' ', '\t']).len();
    let first = indent_of(text);
    let lines = text.split_inclusive('\n');
    lines
        .map(|line| line.get(first.min(indent_of(line))..).unwrap_or(line))
        .collect()
}
