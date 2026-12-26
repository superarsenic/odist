use super::current::numbered;
use super::fields::{Fields, Problem, Read};
use super::parts;
use crate::ImportError;
use crate::budget::Budget;
use sanat_core::encoding::text_from;
use sanat_core::{
    Alignment, Annotation, Attributes, Content, Document, DocumentParts, Id, ListItem,
    MAX_TEXT_COLUMNS, Marks, Node, NodeKind, ParagraphBreak, StyleRef, Text, attribute,
    is_image_object,
};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::ops::RangeInclusive;

const PARAGRAPHS: ImportError = ImportError::DamagedPart("the list of paragraphs");
const CONTAINERS: ImportError = ImportError::DamagedPart("the list of tables and boxes");
const ANNOTATIONS: ImportError = ImportError::DamagedPart("the list of annotations");
const DETAILS: ImportError = ImportError::DamagedPart("a detail of the chapter");

const FORMATTING: Problem = "its formatting cannot be read";
const SPACING: Problem = "its spacing or indents cannot be read";
const FIELDS: Problem = "it has fields that cannot be read";

const MAX_DETAIL_NAME: usize = 200;
const MAX_DETAIL_VALUE: usize = 10_000;
const MAX_LINK: usize = 8192;
const TEXT_SIZE_TENTHS: RangeInclusive<u16> = 40..=4000;

const MAX_SPACE: f64 = 144.0;
const MAX_INDENT: f64 = 288.0;
const STEPS_PER_POINT: f64 = 100.0;

const RUN_FIELDS: [&str; 10] = [
    "length",
    "marks",
    "font",
    "size",
    "color",
    "highlight",
    "object",
    "link",
    "style",
    "annotations",
];

const ANNOTATION_FIELDS: [&str; 8] = [
    "id",
    "kind",
    "author",
    "created",
    "parent",
    "text",
    "formerLook",
    "data",
];

pub fn read(file: Fields, budget: &Budget) -> Result<Document, ImportError> {
    let mut file = Fields::without_nulls(file.into_entries().into()).ok_or(PARAGRAPHS)?;
    let blocks = file
        .list("blocks", "")
        .map_err(|_| PARAGRAPHS)?
        .ok_or(PARAGRAPHS)?;
    let containers = file.list("containers", "").map_err(|_| CONTAINERS)?;
    let annotations = file.list("annotations", "").map_err(|_| ANNOTATIONS)?;
    let blocks = numbered(blocks, budget, read_block, |number, problem| {
        ImportError::Block { number, problem }
    })?;
    let containers = numbered(
        containers.unwrap_or_default(),
        budget,
        read_container,
        |number, problem| ImportError::Container { number, problem },
    )?;
    let annotations = numbered(
        annotations.unwrap_or_default(),
        budget,
        read_annotation,
        |number, problem| ImportError::Annotation { number, problem },
    )?;
    let details = read_details(file.take("details"))?;
    let order: Vec<Id> = blocks.iter().map(|block| block.id).collect();
    let parts = DocumentParts {
        annotations,
        details,
        ..DocumentParts::in_order(Id::generate(), with_notes(in_order(blocks, containers)?))
    };
    let document = Document::from_parts(parts)?;
    if document.blocks().map(|block| block.id).eq(order) {
        Ok(document)
    } else {
        Err(CONTAINERS)
    }
}

fn in_order(blocks: Vec<Node>, containers: Vec<Node>) -> Result<Vec<Node>, ImportError> {
    let count = containers.len();
    let mut waiting: HashMap<Id, Node> =
        containers.into_iter().map(|node| (node.id, node)).collect();
    if waiting.len() != count {
        return Err(CONTAINERS);
    }
    let mut nodes = Vec::with_capacity(blocks.len() + count);
    for block in blocks {
        let mut parent = block.parent;
        while let Some(container) = parent.and_then(|id| waiting.remove(&id)) {
            parent = container.parent;
            nodes.push(container);
        }
        nodes.push(block);
    }
    if waiting.is_empty() {
        Ok(nodes)
    } else {
        Err(CONTAINERS)
    }
}

fn with_notes(mut nodes: Vec<Node>) -> Vec<Node> {
    let is_loose_note = |node: &Node| node.kind == NodeKind::Footnote && node.parent.is_none();
    if let Some(first) = nodes.iter().position(is_loose_note) {
        let notes = Node::container(NodeKind::Notes);
        for note in nodes.iter_mut().filter(|node| is_loose_note(node)) {
            note.parent = Some(notes.id);
        }
        nodes.insert(first, notes);
    }
    nodes
}

fn read_block(value: Value) -> Read<Node> {
    let mut fields = Fields::without_nulls(value).ok_or("it is not an object")?;
    let id = fields
        .id("id", "its id cannot be read")?
        .ok_or("its id is missing")?;
    let style = fields.named("style", StyleRef::from_name, "its style is unknown")?;
    let style = style.ok_or("its style is missing")?;
    let content = fields
        .text("text", "its text cannot be read")?
        .ok_or("its text is missing")?;
    let runs = fields
        .list("runs", FORMATTING)?
        .filter(|runs| !runs.is_empty());
    let text = read_text(&content, runs)?;
    let custom = fields.text("type", "its type cannot be read")?;
    let kept = read_kept(&mut fields, known_attributes)?;
    let (kind, content) = match custom {
        None => (NodeKind::Paragraph, Content::Text(text)),
        Some(name) if is_image_object(&name) && text.is_empty() => (NodeKind::Image, Content::Leaf),
        Some(name) if text.is_empty() => (custom_kind(&name)?, Content::Leaf),
        Some(name) => (custom_kind(&name)?, Content::Text(text)),
    };
    Ok(Node {
        id,
        parent: fields.id("parent", "its parent cannot be read")?,
        style,
        attributes: kept.attributes,
        meta: kept.meta,
        annotations: fields.annotations()?,
        ..Node::new(kind, content)
    })
}

fn custom_kind(name: &str) -> Read<NodeKind> {
    match NodeKind::from_name(name) {
        kind @ NodeKind::Unknown(_) if !name.is_empty() => Ok(kind),
        _ => Err("its type cannot be read"),
    }
}

fn read_container(value: Value) -> Read<Node> {
    let mut fields = Fields::without_nulls(value).ok_or("it is not an object")?;
    let id = fields
        .id("id", "its id cannot be read")?
        .ok_or("its id is missing")?;
    let kind = fields
        .text("type", "its type cannot be read")?
        .ok_or("its type is missing")?;
    let kind = match NodeKind::from_name(&kind) {
        known @ (NodeKind::Table
        | NodeKind::Row
        | NodeKind::Cell
        | NodeKind::Callout
        | NodeKind::Footnote) => known,
        _ => custom_kind(&kind)?,
    };
    let kept = read_kept(&mut fields, |_| Ok(Map::new()))?;
    Ok(Node {
        id,
        parent: fields.id("parent", "its parent cannot be read")?,
        attributes: kept.attributes,
        meta: kept.meta,
        annotations: fields.annotations()?,
        ..Node::container(kind)
    })
}

#[derive(Default)]
struct Kept {
    attributes: Attributes,
    meta: Attributes,
}

impl Kept {
    fn keep(&mut self, name: &str, value: Value) {
        if self.attributes.get(name).is_none() {
            self.attributes = self.attributes.with(name, Some(value));
        } else {
            self.keep_beside(name, value);
        }
    }

    fn keep_beside(&mut self, name: &str, value: Value) {
        let mut free = name.to_owned();
        while self.meta.get(&free).is_some() {
            free.insert_str(0, "former.");
        }
        self.meta = self.meta.with(&free, Some(value));
    }

    fn keep_section(&mut self, name: &str, value: Value) {
        match value {
            Value::Object(entries) => entries
                .into_iter()
                .for_each(|(name, value)| self.keep(&name, value)),
            value => self.keep_beside(name, value),
        }
    }
}

fn read_kept(
    fields: &mut Fields,
    known: impl Fn(&mut Fields) -> Read<Map<String, Value>>,
) -> Read<Kept> {
    let mut preserved = match fields.take("preserved") {
        Some(preserved) => Fields::of(preserved).ok_or(FIELDS)?,
        None => Fields::of(Map::new().into()).ok_or(FIELDS)?,
    };
    let mut kept = Kept {
        attributes: known(fields)?.into_iter().collect(),
        meta: Attributes::default(),
    };
    match preserved.take("meta") {
        Some(Value::Object(entries)) => kept.meta = entries.into_iter().collect(),
        Some(value) => kept.keep_beside("meta", value),
        None => {}
    }
    let attributes = fields.attributes("attributes", "its attributes cannot be read")?;
    for (name, value) in attributes.iter() {
        kept.keep(name, value.clone());
    }
    if let Some(overrides) = preserved.take("overrides") {
        kept.keep_section("overrides", overrides);
    }
    if let Some(style) = preserved.take("style") {
        kept.keep_beside("style", style);
    }
    preserved.end().map_err(|_| FIELDS)?;
    Ok(kept)
}

fn known_attributes(fields: &mut Fields) -> Read<Map<String, Value>> {
    let mut known = match fields.take("format") {
        Some(format) => read_format(format).ok_or(SPACING)?,
        None => Map::new(),
    };
    let mut add = |name: &str, value: Option<Value>| {
        if let Some(value) = value {
            known.insert(name.to_owned(), value);
        }
    };
    let alignment = fields.named(
        "alignment",
        Alignment::from_name,
        "its alignment is unknown",
    )?;
    add(
        attribute::ALIGNMENT,
        alignment.and_then(Alignment::to_attribute),
    );
    let kind = fields.named("break", ParagraphBreak::from_name, "its break is unknown")?;
    add(attribute::BREAK, kind.map(|kind| kind.name().into()));
    if let Some(columns) = fields.take("columns") {
        let columns = columns
            .as_u64()
            .filter(|columns| *columns <= MAX_TEXT_COLUMNS.into());
        let columns = columns.ok_or("its number of columns is impossible")?;
        add(attribute::COLUMNS, (columns > 0).then(|| columns.into()));
    }
    if let Some(list) = fields.take("list") {
        add(
            attribute::LIST,
            read_list(list).ok_or("its list entry cannot be read")?,
        );
    }
    Ok(known)
}

fn read_list(list: Value) -> Option<Option<Value>> {
    let entry = Fields::without_nulls(list)?.into_entries();
    if entry.get("kind")?.as_str()? == "none" {
        let is_plain = entry
            .iter()
            .all(|(name, value)| name == "kind" || *value == 0 || *value == false);
        return is_plain.then_some(None);
    }
    ListItem::from_attribute(&entry.into()).map(|item| Some(item.to_attribute()))
}

fn read_format(format: Value) -> Option<Map<String, Value>> {
    let Value::Object(entries) = format else {
        return None;
    };
    let is_readable = entries.iter().all(|(name, value)| {
        let number = value.as_f64();
        let within = |limits: RangeInclusive<f64>| {
            number.is_some_and(|number| limits.contains(&number) && is_a_whole_step(number))
        };
        match name.as_str() {
            attribute::SPACE_BEFORE | attribute::SPACE_AFTER => within(0.0..=MAX_SPACE),
            attribute::INDENT_START | attribute::INDENT_END => within(0.0..=MAX_INDENT),
            attribute::FIRST_LINE_INDENT => within(-MAX_INDENT..=MAX_INDENT),
            attribute::LINE_SPACING => {
                let mode = entries
                    .get(attribute::LINE_SPACING_MODE)
                    .and_then(Value::as_str);
                mode.and_then(line_spacing_limits).is_some_and(within)
            }
            attribute::LINE_SPACING_MODE => entries.contains_key(attribute::LINE_SPACING),
            attribute::KEEP_WITH_NEXT => value.is_boolean(),
            _ => false,
        }
    });
    is_readable.then_some(entries)
}

fn line_spacing_limits(mode: &str) -> Option<RangeInclusive<f64>> {
    match mode {
        "proportional" => Some(0.5..=4.0),
        "leading" => Some(0.0..=100.0),
        "atLeast" | "exactly" => Some(1.0..=200.0),
        _ => None,
    }
}

fn is_a_whole_step(number: f64) -> bool {
    (number * STEPS_PER_POINT).round() / STEPS_PER_POINT == number
}

fn read_text(content: &str, runs: Option<Vec<Value>>) -> Read<Text> {
    let runs = runs.map(|runs| runs.into_iter().map(known_marks).collect::<Read<Value>>());
    let text = text_from(content, runs.transpose()?).map_err(|_| FORMATTING)?;
    let fit = text.runs().iter().all(|run| are_allowed(&run.marks));
    fit.then_some(text).ok_or(FORMATTING)
}

fn known_marks(run: Value) -> Read<Value> {
    let fields = Fields::without_nulls(run).ok_or(FORMATTING)?;
    let mut entries = fields.into_entries();
    entries.retain(|name, _| RUN_FIELDS.contains(&name.as_str()));
    if entries.get("font").is_some_and(|font| font == "") {
        entries.swap_remove("font");
    }
    if let Some(size) = entries.get_mut("size") {
        let points = size.as_f64().ok_or(FORMATTING)?;
        *size = ((points * 10.0).round() / 10.0).into();
    }
    Ok(entries.into())
}

fn are_allowed(marks: &Marks) -> bool {
    let size_fits = marks
        .size_tenths
        .is_none_or(|size| TEXT_SIZE_TENTHS.contains(&size));
    let link_fits = marks.link.as_ref().is_none_or(|link| {
        !link.is_empty() && link.len() <= MAX_LINK && !link.chars().any(is_unprintable)
    });
    let object_fits = marks.object.as_ref().is_none_or(|object| {
        custom_kind(&object.kind).is_ok() && (object.data.is_null() || object.data.is_object())
    });
    size_fits && link_fits && object_fits
}

fn read_annotation(value: Value) -> Read<Annotation> {
    let fields = Fields::without_nulls(value).ok_or("it is not an object")?;
    let mut entries = fields.into_entries();
    entries.retain(|name, _| ANNOTATION_FIELDS.contains(&name.as_str()));
    if let Some(look) = entries.get_mut("formerLook") {
        let mut marks = Fields::of(known_marks(look.take())?).ok_or(FORMATTING)?;
        marks.take("length");
        *look = marks.into_entries().into();
    }
    let annotation = parts::read_annotation(entries.into())?;
    let look = annotation.former_look.as_deref();
    look.is_none_or(are_allowed)
        .then_some(annotation)
        .ok_or(FORMATTING)
}

fn read_details(details: Option<Value>) -> Result<Attributes, ImportError> {
    let entries = match details {
        None => return Ok(Attributes::default()),
        Some(Value::Object(entries)) => entries,
        Some(_) => return Err(DETAILS),
    };
    let is_name = |name: &str| {
        (1..=MAX_DETAIL_NAME).contains(&name.len())
            && name != "custom/"
            && !name.bytes().any(|byte| byte < b' ')
    };
    let is_value = |value: &Value| {
        value
            .as_str()
            .is_some_and(|text| (1..=MAX_DETAIL_VALUE).contains(&text.len()))
    };
    if entries
        .iter()
        .all(|(name, value)| is_name(name) && is_value(value))
    {
        Ok(entries.into_iter().collect())
    } else {
        Err(DETAILS)
    }
}

fn is_unprintable(character: char) -> bool {
    character.is_control() || matches!(character, '\u{2028}' | '\u{2029}')
}
