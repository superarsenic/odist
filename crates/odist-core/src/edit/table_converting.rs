use super::builder::{Builder, empty_paragraph};
use super::formatting::text_columns_of;
use super::table_rows::caret_place;
use crate::table::{MAX_PLACES_AT_ONCE, places_fit};
use crate::{
    CellPlace, CharOffset, Content, Document, DocumentParts, Id, Node, NodeKind, Operation, Place,
    Position, Selection, Table, Text, Transaction, UndoGrouping, attribute,
};
use std::collections::HashMap;
use std::sync::Arc;

const SEPARATORS: [char; 3] = ['\t', ';', ','];
const BLANKS: [char; 4] = [' ', '\t', '\u{a0}', '\u{202f}'];

fn may_hold_table(document: &Document, parent: Option<Id>) -> bool {
    let depth = document.depth_inside(parent);
    depth.is_ok_and(|depth| depth.has_room_for(&Node::container(NodeKind::Table)))
}

pub fn can_hold_table(document: &Document, selection: Selection) -> bool {
    let place = document.place_of(selection.caret.node);
    place.is_some_and(|place| may_hold_table(document, place.parent))
}

pub(super) struct NewTree {
    pub(super) nodes: Vec<Node>,
    pub(super) id: Id,
    pub(super) first_paragraph: Option<Id>,
}

impl NewTree {
    pub(super) fn table(parent: Option<Id>, rows: impl IntoIterator<Item = Vec<Node>>) -> Self {
        let table = Node::container(NodeKind::Table).inside(parent);
        let id = table.id;
        let mut nodes = vec![table];
        let mut first_paragraph = None;
        for cells in rows {
            let row = Node::container(NodeKind::Row).inside(id);
            let row_id = row.id;
            nodes.push(row);
            for paragraph in cells {
                let cell = Node::container(NodeKind::Cell).inside(row_id);
                let paragraph = paragraph.inside(cell.id);
                first_paragraph = first_paragraph.or(Some(paragraph.id));
                nodes.extend([cell, paragraph]);
            }
        }
        Self {
            nodes,
            id,
            first_paragraph,
        }
    }

    pub(super) fn insert(self, builder: &mut Builder, after: Option<Id>) {
        let mut last_of = HashMap::from([(None, after)]);
        let root = self.id;
        let operations = self.nodes.into_iter().map(|node| {
            let parent = node.parent.filter(|_| node.id != root);
            let after = last_of.insert(parent, Some(node.id)).flatten();
            Operation::InsertNode {
                after,
                node: Arc::new(node),
            }
        });
        builder.push_all(operations.collect());
    }

    pub(super) fn insert_at_caret(
        self,
        builder: &mut Builder,
        document: &Document,
        at: Position,
    ) -> Position {
        let (Some(caret), Some(place)) = (document.node(at.node), document.place_of(at.node))
        else {
            return at;
        };
        let is_empty = caret.kind == NodeKind::Paragraph && caret.text_length() == 0;
        let previous = place.after.and_then(|previous| document.node(previous));
        let follows_a_block = previous.is_some_and(|previous| is_block(previous));
        let starts_a_container = place.parent.is_some() && place.after.is_none();
        let stands_before_the_caret = is_empty && (follows_a_block || starts_a_container);
        let next = next_sibling(document, caret.id);
        let takes_the_place =
            is_empty && follows_a_block && next.is_some_and(|next| is_block(next));

        let (id, first) = (self.id, self.first_paragraph);
        let after = if stands_before_the_caret {
            place.after
        } else {
            Some(caret.id)
        };
        self.insert(builder, after);
        if place.parent.is_none() {
            let text_columns = text_columns_of(document, caret.id).map(Into::into);
            builder.set_attribute(id, attribute::COLUMNS, text_columns);
        }
        if takes_the_place {
            let own_break = caret.attributes.get(attribute::BREAK).cloned();
            if place.parent.is_none() {
                builder.set_attribute(id, attribute::BREAK, own_break);
            }
            builder.remove_node(caret.id);
        }
        builder.ensure_paragraph_after(id);
        first.map_or(at, |first| Position::new(first, 0))
    }
}

fn next_sibling(document: &Document, id: Id) -> Option<&Arc<Node>> {
    let parent = document.node(id)?.parent;
    let siblings = document.siblings(parent);
    let index = siblings.iter().position(|sibling| *sibling == id)?;
    document.node(*siblings.get(index + 1)?)
}

fn is_block(node: &Node) -> bool {
    !node.is_container()
}

pub fn insert_table(
    document: &Document,
    selection: Selection,
    rows: usize,
    columns: usize,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let place = document.place_of(selection.caret.node);
    let places = rows.checked_mul(columns);
    let is_size = places.is_some_and(|places| (1..=MAX_PLACES_AT_ONCE).contains(&places));
    let is_possible = |place: &Place| is_size && may_hold_table(document, place.parent);
    let Some(place) = place.filter(is_possible) else {
        return builder.finish_keeping_selection();
    };
    let row = || (0..columns).map(|_| empty_paragraph(None)).collect();
    let table = NewTree::table(place.parent, std::iter::repeat_with(row).take(rows));
    let landing = table.insert_at_caret(&mut builder, document, selection.caret);
    builder.finish(UndoGrouping::Separate, landing)
}

struct Convertible {
    paragraphs: Vec<Arc<Node>>,
    separator: Option<char>,
}

fn convertible(document: &Document, selection: Selection) -> Option<Convertible> {
    let (start, end) = document.ordered(selection);
    let mut paragraphs: Vec<Arc<Node>> = document
        .blocks_between(start.node, end.node)
        .cloned()
        .collect();
    if paragraphs.len() > 1 && end.offset == CharOffset(0) {
        paragraphs.pop();
    }
    let parent = paragraphs.first()?.parent;
    let are_beside = paragraphs
        .iter()
        .all(|node| node.parent == parent && node.kind == NodeKind::Paragraph);
    let filled = paragraphs.iter().filter_map(|node| node.text());
    let texts: Vec<&str> = filled
        .map(|text| text.as_str())
        .filter(|text| !text.is_empty())
        .collect();
    let separator = separator_of(&texts);
    let is_possible = are_beside
        && !texts.is_empty()
        && are_few_places(&texts, separator)
        && may_hold_table(document, parent);
    is_possible.then_some(Convertible {
        paragraphs,
        separator,
    })
}

pub fn can_convert_to_table(document: &Document, selection: Selection) -> bool {
    convertible(document, selection).is_some()
}

fn are_few_places(rows: &[&str], separator: Option<char>) -> bool {
    let columns = rows.iter().map(|row| {
        let separators = separator.map_or(0, |separator| row.matches(separator).count());
        separators + 1
    });
    let places = rows.len().checked_mul(columns.max().unwrap_or_default());
    places.is_some_and(|places| places <= MAX_PLACES_AT_ONCE)
}

fn separator_of(texts: &[&str]) -> Option<char> {
    SEPARATORS.into_iter().find(|separator| {
        let mut counts = texts.iter().map(|text| text.matches(*separator).count());
        if *separator == '\t' {
            return counts.any(|count| count > 0);
        }
        let first = counts.next().unwrap_or_default();
        first > 0 && texts.len() > 1 && counts.all(|count| count == first)
    })
}

fn cells_of(paragraph: &Node, text: &Text, separator: Option<char>) -> Vec<Node> {
    let Some(separator) = separator else {
        return vec![cell_text(paragraph, text.clone())];
    };
    let mut start = 0;
    let parts = text.as_str().split(separator).map(|part| {
        let length = part.chars().count();
        let trimmed = part.trim_start_matches(BLANKS);
        let from = start + length - trimmed.chars().count();
        let to = from + trimmed.trim_end_matches(BLANKS).chars().count();
        start += length + 1;
        text.slice(CharOffset(from as u32), CharOffset(to as u32))
    });
    parts
        .map(|part| cell_text(paragraph, part.unwrap_or_default()))
        .collect()
}

fn cell_text(paragraph: &Node, text: Text) -> Node {
    Node {
        id: Id::generate(),
        content: Content::Text(text),
        attributes: paragraph
            .attributes
            .with(attribute::BREAK, None)
            .with(attribute::COLUMNS, None),
        ..paragraph.clone()
    }
}

fn padded(mut rows: Vec<Vec<Node>>) -> Vec<Vec<Node>> {
    let columns = rows.iter().map(Vec::len).max().unwrap_or_default();
    for row in &mut rows {
        row.resize_with(columns, || empty_paragraph(None));
    }
    rows
}

pub fn text_to_table(document: &Document, selection: Selection) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let Some(convertible) = convertible(document, selection) else {
        return builder.finish_keeping_selection();
    };
    let Convertible {
        paragraphs,
        separator,
    } = convertible;
    let (Some(first), Some(last)) = (paragraphs.first(), paragraphs.last()) else {
        return builder.finish_keeping_selection();
    };
    let filled = paragraphs.iter().filter(|node| node.text_length() > 0);
    let filled: Vec<(&Node, &Text)> = filled
        .filter_map(|node| Some((&**node, node.text()?)))
        .collect();
    let rows = filled.iter();
    let rows = padded(
        rows.map(|(node, text)| cells_of(node, text, separator))
            .collect(),
    );
    let mut after = last.id;
    let previous = document.place_of(first.id).and_then(|place| place.after);
    if previous
        .and_then(|previous| document.node(previous))
        .is_some_and(|previous| previous.is_container())
    {
        let between = empty_paragraph(first.parent);
        let id = between.id;
        builder.insert_nodes(Some(after), vec![between]);
        after = id;
    }
    let table = NewTree::table(first.parent, rows);
    let (id, landing) = (table.id, table.first_paragraph);
    table.insert(&mut builder, Some(after));
    if first.parent.is_none() {
        for name in [attribute::BREAK, attribute::COLUMNS] {
            builder.set_attribute(id, name, first.attributes.get(name).cloned());
        }
    }
    builder.ensure_paragraph_after(id);
    for paragraph in paragraphs.iter().rev() {
        builder.remove_node(paragraph.id);
    }
    let caret = landing.map_or(selection.caret, |id| Position::new(id, 0));
    builder.finish(UndoGrouping::Separate, caret)
}

pub fn can_convert_to_text(document: &Document, selection: Selection) -> bool {
    document.table_around(selection).is_some_and(|table| {
        let mut open = vec![table.id()];
        while let Some(node) = open.pop().and_then(|id| document.node(id)) {
            if node.is_unknown() || matches!(node.content, Content::Leaf) {
                return false;
            }
            open.extend(node.children());
        }
        true
    })
}

fn row_as_paragraph(document: &Document, table: &Table, row: usize) -> Node {
    let mut text = Text::default();
    let mut column = 0;
    let holders = [Some(table.id()), table.row_id(row)];
    let mut annotations = holders
        .into_iter()
        .flatten()
        .filter_map(|id| document.node(id))
        .fold(Default::default(), |all, node| {
            node.annotations.united_with(&all)
        });
    for cell in table.cells_of_row(row) {
        let tabs = "\t".repeat(cell.place.column - column);
        text = text.joined(&Text::plain(&tabs));
        column = cell.place.column;
        if let Some(node) = document.node(cell.id) {
            annotations = node.annotations.united_with(&annotations);
        }
        for (index, block) in document.blocks_within(cell.id).enumerate() {
            if index > 0 {
                text = text.joined(&Text::plain(" "));
            }
            text = block
                .text()
                .map_or(text.clone(), |added| text.joined(added));
            annotations = block.annotations.united_with(&annotations);
        }
    }
    Node {
        annotations,
        ..Node::paragraph(text)
    }
}

pub fn table_to_text(document: &Document, selection: Selection) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let table = document.table_around(selection);
    let table = table.filter(|_| can_convert_to_text(document, selection));
    let node = table.as_ref().and_then(|table| document.node(table.id()));
    let (Some(table), Some(node)) = (&table, node) else {
        return builder.finish_keeping_selection();
    };
    let mut paragraphs: Vec<Node> = (0..table.row_count())
        .map(|row| row_as_paragraph(document, table, row).inside(node.parent))
        .collect();
    if node.parent.is_none() {
        for (index, paragraph) in paragraphs.iter_mut().enumerate() {
            let columns = node.attributes.get(attribute::COLUMNS).cloned();
            let own_break = node.attributes.get(attribute::BREAK).cloned();
            paragraph.attributes = paragraph
                .attributes
                .with(attribute::COLUMNS, columns)
                .with(attribute::BREAK, own_break.filter(|_| index == 0));
        }
    }
    let ends = paragraphs.first().zip(paragraphs.last());
    let shown = ends.map_or(selection, |(first, last)| Selection {
        anchor: Position::new(first.id, 0),
        caret: Position::new(last.id, last.text_length()),
    });
    builder.insert_nodes(Some(table.id()), paragraphs);
    builder.remove_tree(table.id());
    Transaction {
        selection_after: Some(shown),
        ..builder.finish(UndoGrouping::Separate, shown.caret)
    }
}

fn split_boundary(document: &Document, table: &Table, selection: Selection) -> usize {
    let row = caret_place(document, table, selection).row;
    let last = CellPlace {
        row,
        column: table.column_count().saturating_sub(1),
    };
    table.area_between(CellPlace { row, column: 0 }, last).top
}

pub fn can_split_table(document: &Document, selection: Selection) -> bool {
    document
        .table_around(selection)
        .is_some_and(|table| split_boundary(document, &table, selection) > 0)
}

pub fn split_table(document: &Document, selection: Selection) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let table = document.table_around(selection);
    let table = table.filter(|_| can_split_table(document, selection));
    let node = table.as_ref().and_then(|table| document.node(table.id()));
    let (Some(table), Some(node)) = (&table, node) else {
        return builder.finish_keeping_selection();
    };
    let lower = Node {
        id: Id::generate(),
        content: Content::Children(Arc::default()),
        attributes: node.attributes.with(attribute::BREAK, None),
        ..Node::clone(node)
    };
    let id = lower.id;
    let between = empty_paragraph(node.parent);
    builder.insert_nodes(Some(node.id), vec![between, lower]);
    let boundary = split_boundary(document, table, selection);
    let mut after = None;
    for row in (boundary..table.row_count()).filter_map(|row| table.row_id(row)) {
        let parent = Some(id);
        builder.move_node(row, Place { parent, after });
        after = Some(row);
    }
    builder.finish_keeping_selection()
}

struct Joining {
    upper: Arc<Table>,
    lower: Arc<Table>,
    paragraphs_between: Vec<Id>,
}

impl Joining {
    fn at(document: &Document, selection: Selection) -> Option<Self> {
        let upper = document.table_around(selection)?;
        let mut paragraphs_between = Vec::new();
        let mut next = next_sibling(document, upper.id())?;
        while next.kind == NodeKind::Paragraph && next.text_length() == 0 {
            paragraphs_between.push(next.id);
            next = next_sibling(document, next.id)?;
        }
        let joining = Self {
            lower: document.table(next.id)?,
            upper,
            paragraphs_between,
        };
        joining.fits().then_some(joining)
    }

    fn fits(&self) -> bool {
        let (upper, lower) = (&self.upper, &self.lower);
        let columns = upper.column_count().max(lower.column_count());
        let cells = upper.cells().len() + lower.cells().len();
        [upper, lower].into_iter().all(|table| {
            let missing = columns - table.column_count();
            places_fit(table.row_count(), missing, cells)
        })
    }
}

pub fn can_join_tables(document: &Document, selection: Selection) -> bool {
    Joining::at(document, selection).is_some()
}

pub fn join_tables(document: &Document, selection: Selection) -> Transaction {
    let builder = Builder::new(document, selection);
    let Some(joining) = Joining::at(document, selection) else {
        return builder.finish_keeping_selection();
    };
    let Joining {
        upper,
        lower,
        paragraphs_between,
    } = joining;
    let cells = upper.cells().len() + lower.cells().len();
    let mut builder = builder.bringing_cells(cells);
    let columns = upper.column_count().max(lower.column_count());
    for table in [&upper, &lower] {
        let count = table.column_count();
        if count < columns {
            builder.insert_columns(table, count, count.saturating_sub(1), columns - count);
        }
    }
    let mut after = upper
        .row_count()
        .checked_sub(1)
        .and_then(|row| upper.row_id(row));
    for row in (0..lower.row_count()).filter_map(|row| lower.row_id(row)) {
        builder.set_attribute(row, attribute::HEADER, None);
        let parent = Some(upper.id());
        builder.move_node(row, Place { parent, after });
        after = Some(row);
    }
    if let Some(lower) = document.node(lower.id()) {
        builder.add_annotations(upper.id(), &lower.annotations);
        builder.remove_node(lower.id);
    }
    for paragraph in paragraphs_between.into_iter().rev() {
        builder.remove_node(paragraph);
    }
    let changed = builder.document();
    let parent = changed.node(upper.id()).and_then(|node| node.parent);
    let siblings = changed.siblings(parent).iter();
    let lacks_text = siblings
        .filter_map(|id| changed.node(*id))
        .all(|node| node.is_container());
    if lacks_text {
        builder.ensure_paragraph_after(upper.id());
    }
    builder.finish_keeping_selection()
}

pub fn table_from_tabs(text: &str) -> Option<Document> {
    if !text.contains('\t') {
        return None;
    }
    let text = text.strip_suffix('\n').unwrap_or(text);
    let lines = text.split('\n');
    let lines: Vec<&str> = lines
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect();
    if !are_few_places(&lines, Some('\t')) {
        return None;
    }
    let rows = lines.iter().map(|line| {
        let cells = line.split('\t');
        cells
            .map(|cell| Node::paragraph(Text::plain(cell)))
            .collect()
    });
    let table = NewTree::table(None, padded(rows.collect()));
    Document::from_parts(DocumentParts::in_order(Id::generate(), table.nodes)).ok()
}
