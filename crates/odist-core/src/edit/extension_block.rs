use super::builder::{Builder, has_room_for_tree};
use super::table_converting::NewTree;
use super::table_look::IS_SET;
use crate::style::{BlockField, BlockType, FieldContent};
use crate::{
    Document, DocumentParts, Id, Node, NodeKind, Place, Position, Selection, Table, Text,
    Transaction, UndoGrouping, attribute,
};
use std::collections::HashSet;
use std::sync::Arc;

const SAMPLE: &str = "Text";

impl BlockType {
    fn container(&self, parent: Option<Id>) -> Node {
        let block = Node::container(NodeKind::from_name(&self.id)).inside(parent);
        let style = self.box_style.map(|style| style.name().into());
        let attributes = block
            .attributes
            .with(attribute::CALLOUT_TITLE, Some((*self.name).into()))
            .with(attribute::CALLOUT_KIND, style);
        Node {
            attributes,
            ..block
        }
    }

    fn written(&self, parent: Option<Id>) -> NewTree {
        let block = self.container(parent);
        let id = block.id;
        let mut nodes = vec![block];
        let mut first_paragraph = None;
        for field in &self.fields {
            let field = field.written(id);
            first_paragraph = first_paragraph.or(field.first_paragraph);
            nodes.extend(field.nodes);
        }
        NewTree {
            nodes,
            id,
            first_paragraph,
        }
    }
}

impl BlockField {
    fn written(&self, parent: Id) -> NewTree {
        let mut field = Node::container(NodeKind::from_name(NodeKind::FIELD)).inside(parent);
        field.attributes = field
            .attributes
            .with(attribute::FIELD_NAME, Some((*self.name).into()))
            .with(attribute::CALLOUT_TITLE, Some((*self.title).into()));
        let id = field.id;
        let mut nodes = vec![field];
        let first_paragraph = match &self.content {
            FieldContent::Text(style) => {
                let paragraph = Node::paragraph(Text::default()).styled(*style).inside(id);
                nodes.push(paragraph.clone());
                Some(paragraph.id)
            }
            FieldContent::Values(titles) => {
                let header = titles
                    .iter()
                    .map(|title| Node::paragraph(Text::plain(title)));
                let values = titles.iter().map(|_| Node::paragraph(Text::default()));
                let values: Vec<Node> = values.collect();
                let first_value = values.first().map(|value| value.id);
                let mut table = NewTree::table(Some(id), [header.collect(), values]);
                if let Some(header) = table.nodes.iter_mut().find(|node| is_row(node)) {
                    let is_set = Some(IS_SET.into());
                    header.attributes = header.attributes.with(attribute::HEADER, is_set);
                }
                nodes.extend(table.nodes);
                first_value
            }
        };
        NewTree {
            nodes,
            id,
            first_paragraph,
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

pub fn place_after_field(document: &Document, node: Id) -> Option<Position> {
    let field = document.ancestors(node).find(|node| node.is_field())?;
    let last = document.last_block_within(field.id)?;
    let next = document.next_block(last.id)?;
    let values = document.table_at(next.id).and_then(|table| {
        let row = table.cells_of_row(table.header_row_count());
        document.start_of_cell(row.first()?.id)
    });
    Some(values.unwrap_or(Position::new(next.id, 0)))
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

pub fn sample_of_block(kind: &BlockType) -> Option<Document> {
    let mut nodes = kind.written(None).nodes;
    let fields: HashSet<Id> = nodes
        .iter()
        .filter(|node| node.is_field())
        .map(|node| node.id)
        .collect();
    for node in &mut nodes {
        let is_text_of_field = node.parent.is_some_and(|parent| fields.contains(&parent));
        if node.kind == NodeKind::Paragraph && is_text_of_field {
            let sample = Node::paragraph(Text::plain(SAMPLE));
            node.content = sample.content;
        }
    }
    Document::from_parts(DocumentParts::in_order(Id::generate(), nodes)).ok()
}

pub fn restyle_extension_block(
    document: &Document,
    selection: Selection,
    kind: &BlockType,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let Some(old) = extension_block_around(document, selection).cloned() else {
        return builder.finish_keeping_selection();
    };
    let block = kind.container(old.parent);
    let kept = |name| (name, old.attributes.get(name).cloned());
    let attributes = [attribute::COLUMNS, attribute::BREAK]
        .map(kept)
        .into_iter()
        .fold(block.attributes, |all, (name, value)| all.with(name, value));
    let block = Node {
        attributes,
        annotations: old.annotations.clone(),
        ..block
    };
    let id = block.id;
    builder.insert_nodes(Some(old.id), vec![block]);
    let mut left: Vec<Id> = old.children().to_vec();
    let mut after = None;
    for field in &kind.fields {
        let known = left
            .iter()
            .position(|id| is_called(document, *id, &field.name));
        let known = known.map(|index| left[index]);
        after = Some(match known {
            Some(known) if keeps_its_content(document, known, field) => {
                left.retain(|id| *id != known);
                builder.move_node(known, place_in(id, after));
                let title = Some((*field.title).into());
                builder.set_attribute(known, attribute::CALLOUT_TITLE, title);
                restyle_first_paragraph(&mut builder, known, field);
                known
            }
            known => {
                let fresh = field.written(id);
                let fresh_id = fresh.id;
                fresh.insert(&mut builder, after);
                if let Some(known) = known {
                    move_values(&mut builder, document, known, fresh_id);
                }
                fresh_id
            }
        });
    }
    for child in left {
        if !is_blank(builder.document(), child) {
            builder.move_node(child, place_in(id, after));
            after = Some(child);
        }
    }
    builder.remove_container(old.id);
    if builder.document().holds_selection(selection) {
        return builder.finish_keeping_selection();
    }
    let first = builder.document().first_block_within(id);
    let landing = first.map_or(selection.caret, |first| Position::new(first.id, 0));
    builder.finish(UndoGrouping::Separate, landing)
}

fn place_in(parent: Id, after: Option<Id>) -> Place {
    Place {
        parent: Some(parent),
        after,
    }
}

fn is_called(document: &Document, field: Id, name: &str) -> bool {
    let named = |node: &Node| {
        let own = node.attributes.get(attribute::FIELD_NAME);
        own.and_then(|own| own.as_str()) == Some(name)
    };
    let node = document.node(field);
    node.is_some_and(|node| node.is_field() && named(node))
}

fn only_table(document: &Document, field: Id) -> Option<Arc<Table>> {
    match document.siblings(Some(field)) {
        [table] => document.table(*table),
        _ => None,
    }
}

fn titles_of(document: &Document, table: &Table) -> Vec<String> {
    let cells = table.cells_of_row(0).iter();
    cells.map(|cell| written_in(document, cell.id)).collect()
}

fn written_in(document: &Document, holder: Id) -> String {
    let blocks = document.blocks_within(holder);
    let texts = blocks.filter_map(|block| block.text().map(|text| text.as_str().trim()));
    texts.collect::<Vec<_>>().join(" ")
}

fn keeps_its_content(document: &Document, known: Id, field: &BlockField) -> bool {
    match (&field.content, only_table(document, known)) {
        (FieldContent::Text(_), table) => table.is_none(),
        (FieldContent::Values(_), None) => false,
        (FieldContent::Values(titles), Some(table)) => {
            let now = titles_of(document, &table);
            let is_same = now
                .iter()
                .map(String::as_str)
                .eq(titles.iter().map(|title| &**title));
            is_same || targets(document, &table, titles).is_none()
        }
    }
}

fn targets(document: &Document, table: &Table, titles: &[Arc<str>]) -> Option<Vec<Option<usize>>> {
    if (table.row_count(), table.header_row_count()) != (2, 1) {
        return None;
    }
    let now = titles_of(document, table);
    let values = table.cells_of_row(1);
    let is_plain = now.len() == table.column_count() && values.len() == table.column_count();
    let is_new = |title: &str| now.iter().all(|now| now != title);
    let has_as_many = titles.len() == now.len();
    let target = |(column, now): (usize, &String)| {
        let same = titles.iter().position(|title| **title == **now);
        let renamed = titles
            .get(column)
            .filter(|title| has_as_many && is_new(title));
        same.or(renamed.map(|_| column))
    };
    let targets: Vec<Option<usize>> = now.iter().enumerate().map(target).collect();
    let mut taken = targets.iter().flatten().collect::<Vec<_>>();
    let count = taken.len();
    taken.sort_unstable();
    taken.dedup();
    let mut moved = values.iter().zip(&targets);
    let loses_nothing = moved.all(|(cell, target)| target.is_some() || is_blank(document, cell.id));
    (is_plain && taken.len() == count && loses_nothing).then_some(targets)
}

fn move_values(builder: &mut Builder, document: &Document, known: Id, fresh: Id) {
    let fresh = only_table(builder.document(), fresh);
    let (Some(old), Some(fresh)) = (only_table(document, known), fresh) else {
        return;
    };
    let titles: Vec<Arc<str>> = titles_of(builder.document(), &fresh)
        .into_iter()
        .map(Arc::from)
        .collect();
    let targets = targets(document, &old, &titles).unwrap_or_default();
    for (cell, target) in old.cells_of_row(1).iter().zip(targets) {
        let target = target.and_then(|column| fresh.cells_of_row(1).get(column));
        let Some(target) = target.filter(|_| !is_blank(document, cell.id)) else {
            continue;
        };
        let empty: Vec<Id> = builder.document().siblings(Some(target.id)).to_vec();
        let mut after = None;
        for child in document.siblings(Some(cell.id)) {
            builder.move_node(*child, place_in(target.id, after));
            after = Some(*child);
        }
        for child in empty {
            builder.remove_node(child);
        }
    }
}

fn restyle_first_paragraph(builder: &mut Builder, known: Id, field: &BlockField) {
    let FieldContent::Text(style) = &field.content else {
        return;
    };
    let first = builder.document().siblings(Some(known)).first().copied();
    let first = first.and_then(|first| builder.node(first));
    if let Some(first) = first.filter(|first| first.kind == NodeKind::Paragraph) {
        builder.set_style(first.id, *style);
    }
}

fn is_blank(document: &Document, holder: Id) -> bool {
    let is_title = |block: &Node| {
        let table = document.table_at(block.id);
        table.is_some_and(|table| {
            let cell = document.cell_holding(&table, block.id);
            cell.is_some_and(|cell| cell.place.row < table.header_row_count())
        })
    };
    let mut blocks = document.blocks_within(holder);
    blocks.all(|block| {
        block.kind == NodeKind::Paragraph && (block.text_length() == 0 || is_title(block))
    })
}
