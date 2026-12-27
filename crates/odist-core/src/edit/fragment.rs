use super::builder::{Builder, attributes_of_the_next_paragraph, known_attributes};
use super::copying::{Copying, without_annotations};
use super::removal::is_block_group;
use super::table_cells::paste_cells;
use crate::{
    AnnotationRole, AnnotationSet, CellArea, CharOffset, Content, Document, DocumentParts, Id,
    Node, NodeKind, Place, Position, Selection, Span, Table, TableExtent, Text, Transaction,
    UndoGrouping, attribute,
};
use std::collections::HashSet;

pub fn copy_fragment(document: &Document, selection: Selection) -> Document {
    CopiedNodes::of(document, |copied| {
        copied.leaves_out_deleted = true;
        copied.add_selected(within_one_part(document, selection));
    })
}

pub(super) fn copy_with_deleted(document: &Document, selection: Selection) -> Document {
    CopiedNodes::of(document, |copied| {
        copied.add_selected(within_one_part(document, selection));
    })
}

pub fn copy_table_part(document: &Document, selection: Selection, extent: TableExtent) -> Document {
    let Some(table) = document.table_around(selection) else {
        return copy_fragment(document, selection);
    };
    let extended = document.extend_in_table(selection, extent);
    let area = document.selected_area(&table, extended);
    CopiedNodes::of(document, |copied| {
        copied.leaves_out_deleted = true;
        copied.add_region(&table, area);
    })
}

pub(super) fn copy_blocks(document: &Document, blocks: &[Id]) -> Document {
    CopiedNodes::of(document, |copied| {
        for block in blocks.iter().filter_map(|id| document.node(*id)) {
            copied.add_tree(block, None);
        }
    })
}

pub(super) fn within_one_part(document: &Document, selection: Selection) -> Selection {
    let (start, end) = document.ordered(selection);
    let starts_in_text = document.footnote_holding(start.node).is_none();
    let ends_in_a_note = document.footnote_holding(end.node).is_some();
    match document.last_body_block() {
        Some(last) if starts_in_text && ends_in_a_note => Selection {
            anchor: start,
            caret: Position::new(last.id, last.text_length()),
        },
        _ => selection,
    }
}

struct CopiedNodes<'a> {
    document: &'a Document,
    nodes: Vec<Node>,
    leaves_out_deleted: bool,
}

impl<'a> CopiedNodes<'a> {
    fn of(document: &'a Document, add_content: impl FnOnce(&mut Self)) -> Document {
        let mut copied = Self {
            document,
            nodes: Vec::new(),
            leaves_out_deleted: false,
        };
        add_content(&mut copied);
        copied.clean_texts();
        copied.add_notes();
        let parts = DocumentParts::in_order(Id::generate(), copied.nodes);
        Document::from_parts(parts).unwrap_or_else(|_| Document::with_one_paragraph(Id::generate()))
    }

    fn clean_texts(&mut self) {
        for node in &mut self.nodes {
            if let Content::Text(text) = &node.content {
                node.content = Content::Text(if self.leaves_out_deleted {
                    without_annotations(&without_deleted(text))
                } else {
                    without_annotations(text)
                });
            }
        }
    }

    fn add_selected(&mut self, selection: Selection) {
        let document = self.document;
        let cells = document.selected_cells(selection);
        if let Some(table) = document
            .table_around(selection)
            .filter(|_| !cells.is_empty())
        {
            self.add_region(&table, document.selected_area(&table, selection));
            return;
        }
        let spans = document.selected_spans(selection);
        let whole = WholeBlocks::of(document, &spans);
        let shared = shared_holder(document, &spans, &whole);
        let mut taken = None;
        for span in &spans {
            if taken.is_some_and(|taken| document.is_within(span.node, taken)) {
                continue;
            }
            let outermost = document
                .ancestors(span.node)
                .take_while(|node| Some(node.id) != shared)
                .filter(|node| node.kind == NodeKind::Table || whole.cover(document, node))
                .last();
            taken = outermost.map(|node| node.id);
            match outermost {
                Some(node) if node.kind == NodeKind::Table => self.add_rows(node.id, span, &spans),
                Some(node) => self.add_tree(node, None),
                None => self.add_slice(span),
            }
        }
    }

    fn add_rows(&mut self, table: Id, first: &Span, spans: &[Span]) {
        let document = self.document;
        let Some(table) = document.table(table) else {
            return;
        };
        let place_of = |span: &Span| {
            document
                .cell_holding(&table, span.node)
                .map(|cell| cell.place)
        };
        let last = spans.iter().rev().find_map(place_of);
        if let (Some(mut from), Some(mut to)) = (place_of(first), last) {
            from.column = 0;
            to.column = table.column_count().saturating_sub(1);
            self.add_region(&table, table.area_between(from, to));
        }
    }

    fn add_region(&mut self, table: &Table, area: CellArea) {
        let document = self.document;
        let Some(node) = document.node(table.id()) else {
            return;
        };
        let cells = table.cells_in(area);
        let filled: HashSet<usize> = cells.iter().map(|cell| cell.place.row).collect();
        let shares = document.shares_of(table, area);
        let widths = shares.map(|shares| shares.into());
        self.nodes.push(Node {
            attributes: node.attributes.with(attribute::COLUMN_WIDTHS, widths),
            ..without_children(node, None)
        });
        for cells in cells.chunk_by(|one, next| one.place.row == next.place.row) {
            let row = cells.first().and_then(|cell| table.row_id(cell.place.row));
            let Some(row_node) = row.and_then(|id| document.node(id)) else {
                continue;
            };
            self.nodes
                .push(without_children(row_node, Some(table.id())));
            for cell in cells {
                let Some(node) = document.node(cell.id) else {
                    continue;
                };
                let covered = cell.place.row..cell.end_row();
                let span = covered.filter(|row| filled.contains(row)).count();
                let first = self.nodes.len();
                self.add_tree(node, Some(row_node.id));
                let Some(copy) = self.nodes.get_mut(first) else {
                    continue;
                };
                let spans = [
                    (attribute::ROW_SPAN, span),
                    (attribute::COLUMN_SPAN, cell.column_span),
                ];
                for (name, span) in spans {
                    if copy.stored_span(name) != span {
                        let value = (span > 1).then(|| span.into());
                        copy.attributes = copy.attributes.with(name, value);
                    }
                }
            }
        }
    }

    fn add_tree(&mut self, node: &Node, parent: Option<Id>) {
        let document = self.document;
        self.nodes.push(without_children(node, parent));
        for child in node.children() {
            if let Some(child) = document.node(*child) {
                self.add_tree(child, Some(node.id));
            }
        }
    }

    fn add_slice(&mut self, span: &Span) {
        let Some(node) = self.document.node(span.node) else {
            return;
        };
        let mut slice = without_children(node, None);
        if let Some(text) = node.text() {
            let is_whole = span.from == CharOffset(0) && span.to == text.len();
            if !is_whole {
                let covered = text.slice(span.from, span.to).unwrap_or_default();
                slice.kind = NodeKind::Paragraph;
                slice.content = Content::Text(covered);
                slice.attributes = known_attributes(node);
            }
            if span.from > CharOffset(0) {
                slice.attributes = slice.attributes.with(attribute::BREAK, None);
            }
        }
        self.nodes.push(slice);
    }

    fn add_notes(&mut self) {
        let document = self.document;
        let mut seen = HashSet::new();
        let marked: Vec<Id> = self
            .nodes
            .iter()
            .flat_map(Node::footnote_marks)
            .map(|(note, _)| note)
            .filter(|note| seen.insert(*note))
            .collect();
        let mut notes = marked
            .into_iter()
            .filter_map(|note| document.node(note))
            .filter(|node| node.kind == NodeKind::Footnote)
            .peekable();
        if notes.peek().is_none() {
            return;
        }
        let holder = Node::container(NodeKind::Notes);
        let id = holder.id;
        self.nodes.push(holder);
        for note in notes {
            self.add_tree(note, Some(id));
        }
    }
}

fn without_deleted(text: &Text) -> Text {
    let mut start = 0;
    let mut kept = Text::default();
    for run in text.runs() {
        let end = start + run.length;
        let mut marks = run.marks.annotations.iter();
        if !marks.any(|mark| mark.role == AnnotationRole::Deletion)
            && let Some(part) = text.slice(CharOffset(start), CharOffset(end))
        {
            kept = kept.joined(&part);
        }
        start = end;
    }
    kept
}

struct WholeBlocks(HashSet<Id>);

impl WholeBlocks {
    fn of(document: &Document, spans: &[Span]) -> Self {
        let is_whole = |span: &&Span| {
            document
                .node(span.node)
                .is_some_and(|node| span.from.0 == 0 && span.to.0 == node.text_length())
        };
        Self(
            spans
                .iter()
                .filter(is_whole)
                .map(|span| span.node)
                .collect(),
        )
    }

    fn cover(&self, document: &Document, node: &Node) -> bool {
        let first = document.first_block_within(node.id);
        let last = document.last_block_within(node.id);
        is_block_group(node)
            && [first, last]
                .into_iter()
                .all(|block| block.is_some_and(|block| self.0.contains(&block.id)))
    }
}

fn shared_holder(document: &Document, spans: &[Span], whole: &WholeBlocks) -> Option<Id> {
    let (first, last) = (spans.first()?.node, spans.last()?.node);
    let mut holder = document
        .ancestors(first)
        .find(|node| node.holds_blocks() && document.is_within(last, node.id));
    while let Some(node) = holder.filter(|node| first != last && whole.cover(document, node)) {
        holder = node.parent.and_then(|parent| document.node(parent));
    }
    holder.map(|node| node.id)
}

fn without_children(node: &Node, parent: Option<Id>) -> Node {
    let content = match &node.content {
        Content::Text(text) => Content::Text(text.clone()),
        Content::Children(_) => Content::Children([].into()),
        Content::Leaf => Content::Leaf,
    };
    Node {
        parent,
        content,
        annotations: AnnotationSet::default(),
        ..node.clone()
    }
}

pub fn paste_fragment(
    document: &Document,
    selection: Selection,
    fragment: &Document,
) -> Transaction {
    let table = document.table_at(selection.caret.node);
    let source = match fragment.body_roots() {
        [only] => fragment.table(*only).filter(|_| table.is_some()),
        _ => None,
    };
    let Some(source) = source else {
        return paste_nested(document, selection, fragment);
    };
    match source.cells() {
        [cell] if source.column_count() == 1 && document.selected_cells(selection).is_empty() => {
            paste_blocks_of(
                document,
                selection,
                fragment,
                fragment.siblings(Some(cell.id)),
            )
        }
        _ => paste_cells(document, selection, fragment, &source),
    }
}

pub fn paste_nested(document: &Document, selection: Selection, fragment: &Document) -> Transaction {
    paste_blocks_of(document, selection, fragment, fragment.body_roots())
}

fn paste_blocks_of(
    document: &Document,
    selection: Selection,
    fragment: &Document,
    roots: &[Id],
) -> Transaction {
    let mut builder = Builder::tracking(document, selection);
    if roots.is_empty() || !document.holds_selection(selection) {
        return builder.finish_keeping_selection();
    }
    let caret = builder.replace_selected();
    let caret = builder.beside_a_leaf(caret);
    let mut copying = Copying::from(fragment);
    let end = paste_into(&mut builder, &mut copying, caret, fragment, roots);
    paste_notes(&mut builder, copying, fragment);
    builder.finish(UndoGrouping::Separate, end)
}

pub(super) fn paste_into(
    builder: &mut Builder,
    copying: &mut Copying,
    caret: Position,
    fragment: &Document,
    roots: &[Id],
) -> Position {
    let only = match roots {
        [only] => fragment.node(*only),
        _ => None,
    };
    let Some(only) = only.filter(|node| node.kind == NodeKind::Paragraph) else {
        return paste_blocks(builder, copying, caret, fragment, roots);
    };
    let text = only.text().map(|text| copying.copied_text(text));
    let text = text.unwrap_or_default();
    let end = Position::new(caret.node, caret.offset.0 + text.len().0);
    builder.write_text(caret, text);
    end
}

fn paste_blocks(
    builder: &mut Builder,
    copying: &mut Copying,
    caret: Position,
    fragment: &Document,
    roots: &[Id],
) -> Position {
    let Some(target) = builder.node(caret.node) else {
        return caret;
    };
    let tail = target
        .text()
        .and_then(|text| text.slice(caret.offset, text.len()))
        .unwrap_or_default();
    builder.cut(target.id, caret.offset, CharOffset(target.text_length()));
    let keeps_its_look = builder.writer.is_some() && target.text_length() > 0;
    let mut rest = roots;
    let first = roots.first().and_then(|id| fragment.node(*id));
    let first_text = first
        .filter(|node| node.kind == NodeKind::Paragraph)
        .and_then(|node| Some((node, node.text()?)));
    if let Some((node, text)) = first_text {
        builder.write_text(caret, copying.copied_text(text));
        if caret.offset == CharOffset(0) && !keeps_its_look {
            builder.adopt_look(target.id, node);
        }
        rest = roots.get(1..).unwrap_or_default();
    }
    let last = copying.copy_fitting(builder.document(), rest, target.parent, Some(target.id));
    let written = std::mem::take(&mut copying.operations);
    builder.push_written(written, target.parent, caret);
    let last = last.and_then(|id| builder.node(id));
    let Some(last) = last.filter(|node| node.id != target.id) else {
        return caret;
    };
    let end = if last.kind == NodeKind::Paragraph {
        let end = Position::new(last.id, last.text_length());
        if !tail.is_empty() {
            builder.insert_text(end, tail);
            let unbroken = Node {
                attributes: target.attributes.with(attribute::BREAK, None),
                ..Node::clone(&target)
            };
            builder.adopt_look(last.id, &unbroken);
        }
        end
    } else {
        Position::new(paragraph_after(builder, &last, &target, tail), 0)
    };
    if first_text.is_none() && caret.offset == CharOffset(0) && !keeps_its_look {
        remove_emptied(builder, &target, first);
    }
    end
}

fn paragraph_after(builder: &mut Builder, last: &Node, target: &Node, tail: Text) -> Id {
    let next = builder.document().next_block(last.id);
    let next = next.filter(|next| next.parent == target.parent);
    if let Some(next) = next.filter(|_| tail.is_empty()) {
        return next.id;
    }
    let after = Node {
        style: target.style,
        attributes: attributes_of_the_next_paragraph(target),
        annotations: if tail.is_empty() {
            AnnotationSet::default()
        } else {
            target.annotations.ranges()
        },
        ..Node::paragraph(tail).inside(target.parent)
    };
    let id = after.id;
    builder.insert_nodes(Some(last.id), vec![after]);
    builder.mark_break_as_new(id, Position::new(last.id, 0));
    id
}

fn remove_emptied(builder: &mut Builder, target: &Node, first: Option<&std::sync::Arc<Node>>) {
    let place = builder.document().place_of(target.id);
    let follows_a_block = place
        .and_then(|place| builder.document().node(place.after?))
        .is_some_and(|node| !node.is_container());
    let starts_without_content = first.is_some_and(|node| node.kind.has_no_content());
    if target.kind != NodeKind::Paragraph || !(follows_a_block || starts_without_content) {
        return;
    }
    let siblings = builder.document().siblings(target.parent);
    let index = siblings.iter().position(|id| *id == target.id);
    let next = index.and_then(|index| siblings.get(index + 1)).copied();
    builder.remove_node(target.id);
    let own_break = target.attributes.get(attribute::BREAK).cloned();
    if let (Some(next), Some(own_break), None) = (next, own_break, target.parent) {
        builder.set_attribute(next, attribute::BREAK, Some(own_break));
    }
}

pub(super) fn paste_notes(builder: &mut Builder, copying: Copying, fragment: &Document) {
    let notes = copying.notes;
    let mut copying = Copying::from(fragment);
    let mut holder: Option<Place> = None;
    for note in notes {
        let original = fragment.node(note.original);
        let Some(original) = original.filter(|node| node.kind == NodeKind::Footnote) else {
            continue;
        };
        let place = holder.unwrap_or_else(|| {
            let parent = builder.notes_or_new();
            let siblings = builder.document().siblings(Some(parent));
            Place {
                parent: Some(parent),
                after: siblings.last().copied(),
            }
        });
        copying.copy(original, note.copy, place);
        holder = Some(Place {
            after: Some(note.copy),
            ..place
        });
    }
    builder.push_all(copying.operations);
}
