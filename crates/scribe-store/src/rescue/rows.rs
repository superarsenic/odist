use super::pages::{Cell, Layout, Pages, Record, Tree};
use crate::check::CheckValue;
use scribe_core::encoding::{annotations_from, marks_from, text_from};
use scribe_core::{Annotation, Attributes, Content, Id, Node, NodeKind, StyleRef, Text};
use serde_json::Value;
use std::collections::HashSet;
use std::sync::Arc;

const NODE_COLUMNS: usize = 11;
const ANNOTATION_COLUMNS: usize = 9;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Problem {
    Formatting,
    Characters,
    Part(&'static str),
}

pub(super) struct FoundNode {
    pub(super) node: Node,
    pub(super) position: Vec<u8>,
    pub(super) problems: Vec<Problem>,
}

pub(super) fn cell(record: &Record, column: usize) -> &Cell {
    record.get(column).unwrap_or(&Cell::Null)
}

pub(super) fn id(cell: &Cell) -> Option<Id> {
    match cell {
        Cell::Blob(bytes) => Some(Id::from_bytes(bytes.as_slice().try_into().ok()?)),
        _ => None,
    }
}

pub(super) fn text(cell: &Cell) -> Option<&str> {
    match cell {
        Cell::Text(bytes) => std::str::from_utf8(bytes).ok(),
        _ => None,
    }
}

fn is_text_or_null(cell: &Cell) -> bool {
    matches!(cell, Cell::Null | Cell::Text(_))
}

fn is_id_or_null(cell: &Cell) -> bool {
    *cell == Cell::Null || id(cell).is_some()
}

fn looks_like_a_node(record: &Record) -> bool {
    record.len() >= NODE_COLUMNS
        && id(cell(record, 0)).is_some()
        && id(cell(record, 1)).is_some()
        && is_id_or_null(cell(record, 2))
        && matches!(cell(record, 3), Cell::Blob(_))
        && matches!(cell(record, 4), Cell::Text(_))
        && (5..NODE_COLUMNS).all(|column| is_text_or_null(cell(record, column)))
}

fn looks_like_an_annotation(record: &Record) -> bool {
    record.len() >= ANNOTATION_COLUMNS
        && id(cell(record, 0)).is_some()
        && id(cell(record, 1)).is_some()
        && matches!(cell(record, 2), Cell::Text(_))
        && id(cell(record, 3)).is_some()
        && matches!(cell(record, 4), Cell::Integer(_))
        && is_id_or_null(cell(record, 5))
        && (6..ANNOTATION_COLUMNS).all(|column| is_text_or_null(cell(record, column)))
}

fn records(pages: &Pages, root: Option<usize>, is_one: fn(&Record) -> bool) -> Tree {
    let mut tree = pages.tree(root, Layout::Keyed);
    if !tree.is_whole {
        let mut known: HashSet<Id> = tree
            .records
            .iter()
            .filter_map(|record| id(cell(record, 0)))
            .collect();
        let others = pages.records_outside(&tree, Layout::Keyed).into_iter();
        let others = others.filter(is_one);
        let others = others.filter(|record| id(cell(record, 0)).is_some_and(|id| known.insert(id)));
        let others: Vec<Record> = others.collect();
        tree.records.extend(others);
    }
    tree
}

pub(super) fn node_records(pages: &Pages, root: Option<usize>) -> Tree {
    records(pages, root, looks_like_a_node)
}

pub(super) fn annotation_records(pages: &Pages, root: Option<usize>) -> Tree {
    records(pages, root, looks_like_an_annotation)
}

pub(super) fn check_of(table: &str, record: &Record, skipped: usize, columns: usize) -> CheckValue {
    let cells = (0..columns).filter(|column| *column != skipped);
    let numbers: Vec<_> = cells
        .map(|column| {
            let cell = cell(record, column);
            let number = match cell {
                Cell::Integer(number) => number.to_be_bytes(),
                _ => [0; size_of::<i64>()],
            };
            (cell, number)
        })
        .collect();
    let fields = numbers.iter().map(|(cell, number)| match cell {
        Cell::Null => None,
        Cell::Text(bytes) | Cell::Blob(bytes) => Some(bytes.as_slice()),
        Cell::Integer(_) | Cell::Real => Some(&number[..]),
    });
    CheckValue::of_fields(table, fields)
}

pub(super) fn check_of_node(record: &Record) -> CheckValue {
    check_of(crate::saved_rows::NODES, record, 1, NODE_COLUMNS)
}

pub(super) fn check_of_annotation(record: &Record) -> CheckValue {
    check_of(
        crate::saved_rows::ANNOTATIONS,
        record,
        1,
        ANNOTATION_COLUMNS,
    )
}

fn json(cell: &Cell) -> Option<Option<Value>> {
    match cell {
        Cell::Null => Some(None),
        cell => serde_json::from_str(text(cell)?).ok().map(Some),
    }
}

struct NodeReader<'a> {
    record: &'a Record,
    problems: Vec<Problem>,
}

impl NodeReader<'_> {
    fn part<T: Default>(
        &mut self,
        column: usize,
        name: &'static str,
        read: impl FnOnce(&Cell) -> Option<T>,
    ) -> T {
        read(cell(self.record, column)).unwrap_or_else(|| {
            self.problems.push(Problem::Part(name));
            T::default()
        })
    }

    fn attributes(&mut self, column: usize, name: &'static str) -> Attributes {
        self.part(column, name, |cell| match json(cell)? {
            None => Some(Attributes::default()),
            Some(Value::Object(entries)) => Some(entries.into_iter().collect()),
            Some(_) => None,
        })
    }

    fn text(&mut self, bytes: &[u8]) -> Text {
        let content = String::from_utf8_lossy(bytes);
        if content.as_bytes() != bytes {
            self.problems.push(Problem::Characters);
        }
        let runs = json(cell(self.record, 10));
        let read = runs.and_then(|runs| text_from(&content, runs).ok());
        let read = read.filter(Text::objects_sit_on_their_character);
        read.unwrap_or_else(|| {
            self.problems.push(Problem::Formatting);
            Text::plain(&content)
        })
    }

    fn kind_and_content(&mut self) -> (NodeKind, Content) {
        let name = text(cell(self.record, 4)).filter(|name| !name.is_empty());
        let kind = name.map(NodeKind::from_name);
        match (cell(self.record, 9), kind) {
            (Cell::Text(bytes), kind) => {
                let text = Content::Text(self.text(bytes));
                match kind {
                    Some(kind @ (NodeKind::Paragraph | NodeKind::Unknown(_))) => (kind, text),
                    _ => {
                        self.problems.push(Problem::Part("kind"));
                        (NodeKind::Paragraph, text)
                    }
                }
            }
            (_, Some(NodeKind::Paragraph) | None) => {
                self.problems.push(Problem::Characters);
                (NodeKind::Paragraph, Content::Text(Text::default()))
            }
            (_, Some(kind)) => (kind, Content::Leaf),
        }
    }
}

pub(super) fn node_from(record: &Record) -> Option<FoundNode> {
    let mut reader = NodeReader {
        record,
        problems: Vec::new(),
    };
    let (kind, content) = reader.kind_and_content();
    let node = Node {
        id: id(cell(record, 0))?,
        parent: match cell(record, 2) {
            Cell::Null => None,
            parent => Some(id(parent).unwrap_or(Id::NIL)),
        },
        kind,
        style: reader.part(5, "style", |cell| match cell {
            Cell::Null => Some(StyleRef::default()),
            name => StyleRef::from_name(text(name)?),
        }),
        attributes: reader.attributes(6, "attributes"),
        meta: reader.attributes(7, "additional data"),
        annotations: reader.part(8, "comments", |cell| annotations_from(json(cell)?).ok()),
        content,
    };
    Some(FoundNode {
        node,
        position: match cell(record, 3) {
            Cell::Blob(position) => position.clone(),
            _ => Vec::new(),
        },
        problems: reader.problems,
    })
}

pub(super) fn annotation_from(record: &Record) -> Option<Annotation> {
    let parent = cell(record, 5);
    let look = json(cell(record, 7))?.map(marks_from).transpose().ok()?;
    let annotation = Annotation {
        id: id(cell(record, 0))?,
        kind: text(cell(record, 2))?.into(),
        author: id(cell(record, 3))?,
        created_ms: match cell(record, 4) {
            Cell::Integer(time) => *time,
            _ => return None,
        },
        parent: is_id_or_null(parent).then(|| id(parent))?,
        text: text(cell(record, 6))?.into(),
        former_look: look.map(Arc::new),
        data: json(cell(record, 8))?.unwrap_or_default(),
    };
    annotation.is_valid().then_some(annotation)
}
