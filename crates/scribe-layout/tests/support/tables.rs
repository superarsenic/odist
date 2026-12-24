use super::{PALETTE, document_of, plain, with};
use scribe_core::{Document, Id, Node, NodeKind, Operation, Table, TableCell, Transaction};
use scribe_layout::{Changes, DocumentLayout};
use scribe_scene::Rectangle;
use std::sync::Arc;

pub const LETTERS: [&[&str]; 3] = [
    &["aaa", "bbb", "ccc"],
    &["ddd", "eee", "fff"],
    &["ggg", "hhh", "iii"],
];

pub struct NewCell {
    pub text: String,
    pub attributes: Vec<(&'static str, &'static str)>,
}

impl From<&str> for NewCell {
    fn from(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            attributes: Vec::new(),
        }
    }
}

pub fn table_nodes(parent: Option<Id>, rows: Vec<Vec<NewCell>>) -> Vec<Node> {
    let within = |node: Node, parent: Option<Id>| match parent {
        Some(parent) => node.inside(parent),
        None => node,
    };
    let table = within(Node::container(NodeKind::Table), parent);
    let table_id = table.id;
    let mut nodes = vec![table];
    for cells in rows {
        let row = Node::container(NodeKind::Row).inside(table_id);
        let row_id = row.id;
        nodes.push(row);
        for new in cells {
            let mut cell = Node::container(NodeKind::Cell).inside(row_id);
            for (name, value) in new.attributes {
                cell = with(cell, name, value);
            }
            let id = cell.id;
            nodes.push(cell);
            nodes.push(plain(&new.text).inside(id));
        }
    }
    nodes
}

pub fn cells(rows: &[&[&str]]) -> Vec<Vec<NewCell>> {
    rows.iter()
        .map(|row| row.iter().map(|text| NewCell::from(*text)).collect())
        .collect()
}

pub fn between(table: Vec<Node>) -> Document {
    let mut nodes = vec![plain("before")];
    nodes.extend(table);
    nodes.push(plain("after"));
    document_of(nodes)
}

pub fn letters() -> Document {
    between(table_nodes(None, cells(&LETTERS)))
}

pub fn table_in(document: &Document) -> Arc<Table> {
    let is_table = |id: &&Id| document.node(**id).unwrap().kind == NodeKind::Table;
    let id = document.roots().iter().find(is_table).unwrap();
    document.table(*id).unwrap()
}

pub fn block_of(document: &Document, text: &str) -> usize {
    let is_wanted = |node: &Node| node.text().unwrap().as_str() == text;
    document.blocks().position(|node| is_wanted(node)).unwrap()
}

pub fn cell_with(document: &Document, text: &str) -> TableCell {
    let block = document.block_at(block_of(document, text)).unwrap().id;
    let table = document.table_at(block).unwrap();
    *document.cell_holding(&table, block).unwrap()
}

pub fn cell_area(layout: &DocumentLayout, text: &str) -> Rectangle {
    let areas = layout.cell_areas(cell_with(layout.document(), text).id);
    assert_eq!(areas.len(), 1);
    areas[0]
}

pub fn apply(layout: &mut DocumentLayout, transaction: &Transaction) {
    let document = layout.document().apply(transaction).unwrap();
    layout.update(document, &Changes::of(transaction));
}

pub fn set(layout: &mut DocumentLayout, node: Id, name: &str, value: &str) {
    let from = layout.document().node(node).unwrap();
    let from = from.attributes.get(name).cloned();
    let change = Transaction::new(vec![Operation::SetAttribute {
        node,
        name: name.into(),
        from,
        to: Some(value.into()),
    }]);
    apply(layout, &change);
}

pub fn line_color() -> scribe_scene::Color {
    PALETTE.line_numbers
}
