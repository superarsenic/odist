use super::builder::{Builder, has_room_for_tree};
use super::table_converting::NewTree;
use super::table_look::IS_SET;
use crate::{
    Document, DocumentParts, Id, Node, NodeKind, Position, Selection, StyleRef, Text, Transaction,
    UndoGrouping, attribute,
};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockType {
    pub id: Arc<str>,
    pub name: Arc<str>,
    pub box_style: Option<Arc<str>>,
    pub fields: Vec<BlockField>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockField {
    pub name: Arc<str>,
    pub title: Arc<str>,
    pub content: FieldContent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldContent {
    Text(StyleRef),
    Values(Vec<Arc<str>>),
}

impl BlockType {
    fn written(&self, parent: Option<Id>) -> NewTree {
        let mut block = Node::container(NodeKind::from_name(&self.id)).inside(parent);
        block.attributes = block
            .attributes
            .with(attribute::CALLOUT_TITLE, Some((*self.name).into()))
            .with(
                attribute::CALLOUT_KIND,
                self.box_style.as_deref().map(Into::into),
            );
        let id = block.id;
        let mut tree = NewTree {
            nodes: vec![block],
            id,
            first_paragraph: None,
        };
        for field in &self.fields {
            field.write_into(&mut tree);
        }
        tree
    }
}

impl BlockField {
    fn write_into(&self, tree: &mut NewTree) {
        let mut field = Node::container(NodeKind::from_name(NodeKind::FIELD)).inside(tree.id);
        field.attributes = field
            .attributes
            .with(attribute::FIELD_NAME, Some((*self.name).into()))
            .with(attribute::CALLOUT_TITLE, Some((*self.title).into()));
        let id = field.id;
        tree.nodes.push(field);
        match &self.content {
            FieldContent::Text(style) => {
                let paragraph = Node::paragraph(Text::default()).styled(*style).inside(id);
                tree.first_paragraph = tree.first_paragraph.or(Some(paragraph.id));
                tree.nodes.push(paragraph);
            }
            FieldContent::Values(columns) => {
                let titles = columns
                    .iter()
                    .map(|title| Node::paragraph(Text::plain(title)));
                let values = columns.iter().map(|_| Node::paragraph(Text::default()));
                let values: Vec<Node> = values.collect();
                let first_value = values.first().map(|value| value.id);
                let mut table = NewTree::table(Some(id), [titles.collect(), values]);
                if let Some(header) = table.nodes.iter_mut().find(|node| is_row(node)) {
                    let is_set = Some(IS_SET.into());
                    header.attributes = header.attributes.with(attribute::HEADER, is_set);
                }
                tree.first_paragraph = tree.first_paragraph.or(first_value);
                tree.nodes.extend(table.nodes);
            }
        }
    }
}

fn is_row(node: &Node) -> bool {
    node.kind == NodeKind::Row
}

fn fits(document: &Document, tree: &NewTree, parent: Option<Id>) -> bool {
    let alone = tree.nodes.iter().cloned().map(|node| Node {
        parent: node.parent.filter(|_| node.id != tree.id),
        ..node
    });
    let mut nodes: Vec<Node> = alone.collect();
    nodes.push(Node::paragraph(Text::default()));
    let Ok(alone) = Document::from_parts(DocumentParts::in_order(Id::generate(), nodes)) else {
        return false;
    };
    let depth = document.depth_inside(parent);
    depth.is_ok_and(|depth| has_room_for_tree(depth, &alone, tree.id))
}

pub fn insert_extension_block(
    document: &Document,
    selection: Selection,
    kind: &BlockType,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let Some(place) = document.place_of(selection.caret.node) else {
        return builder.finish_keeping_selection();
    };
    let tree = kind.written(place.parent);
    if tree.first_paragraph.is_none() || !fits(document, &tree, place.parent) {
        return builder.finish_keeping_selection();
    }
    let landing = tree.insert_at_caret(&mut builder, document, selection.caret);
    builder.finish(UndoGrouping::Separate, landing)
}

pub fn extension_block_around(document: &Document, selection: Selection) -> Option<&Arc<Node>> {
    document.ancestors(selection.caret.node).find(|node| {
        node.is_framed()
            && node.is_unknown()
            && !node.is_field()
            && document.is_within(selection.anchor.node, node.id)
    })
}

pub fn remove_extension_block(document: &Document, selection: Selection) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let Some(id) = extension_block_around(document, selection).map(|block| block.id) else {
        return builder.finish_keeping_selection();
    };
    let first = document.first_block_within(id);
    let previous = first.and_then(|first| document.previous_block(first.id));
    let previous = previous.map(|block| block.id);
    builder.remove_container(id);
    builder.ensure_trailing_paragraph();
    let left = builder.document();
    let next = match previous {
        Some(previous) => left.next_block(previous).or_else(|| left.node(previous)),
        None => left.first_block(),
    };
    match next.map(|next| next.id) {
        Some(next) => builder.finish(UndoGrouping::Separate, Position::new(next, 0)),
        None => builder.finish_keeping_selection(),
    }
}
