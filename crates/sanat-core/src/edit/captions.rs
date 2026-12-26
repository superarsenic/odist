use super::builder::Builder;
use super::formatting::text_columns_of;
use crate::{
    CharOffset, Document, Id, Marks, Node, NodeKind, Operation, Position, Selection, StyleRef,
    Text, Transaction, UndoGrouping, attribute,
};

const LABEL: &str = "Table ";

pub fn add_table_caption(document: &Document, selection: Selection) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let table = document.table_around(selection);
    let Some((table, place)) =
        table.and_then(|table| Some((table.id(), document.place_of(table.id())?)))
    else {
        return builder.finish_keeping_selection();
    };
    let before = place.after.and_then(|before| document.node(before));
    if let Some(caption) = before.filter(|node| is_caption(node)) {
        let end = Position::new(caption.id, caption.text_length());
        return builder.finish(UndoGrouping::Separate, end);
    }
    let first = document.first_block_within(table);
    let columns = first
        .filter(|_| place.parent.is_none())
        .and_then(|block| text_columns_of(document, block.id));
    let caption = Node::paragraph(Text::plain(&format!("{LABEL}1: ")));
    let caption = Node {
        attributes: caption
            .attributes
            .with(attribute::COLUMNS, columns.map(Into::into)),
        ..caption.styled(StyleRef::Caption).inside(place.parent)
    };
    let end = Position::new(caption.id, caption.text_length());
    builder.insert_nodes(place.after, vec![caption]);
    builder.finish(UndoGrouping::Separate, end)
}

fn is_caption(node: &Node) -> bool {
    node.kind == NodeKind::Paragraph && node.style == StyleRef::Caption
}

impl Node {
    fn caption_number(&self) -> Option<&str> {
        let text = self.text().filter(|_| is_caption(self))?;
        let rest = text.as_str().strip_prefix(LABEL)?;
        let is_digit = |letter: char| letter.is_ascii_digit();
        let digits = rest.find(|letter| !is_digit(letter)).unwrap_or(rest.len());
        rest.get(..digits).filter(|digits| !digits.is_empty())
    }
}

pub(super) fn may_change_captions(document: &Document, operation: &Operation) -> bool {
    match operation {
        Operation::InsertText { node, .. } | Operation::DeleteText { node, .. } => {
            document.node(*node).is_some_and(|node| is_caption(node))
        }
        Operation::InsertNode { node, .. } | Operation::RemoveNode { node, .. } => is_caption(node),
        Operation::SetStyle { from, to, .. } => [from, to].contains(&&StyleRef::Caption),
        Operation::MoveNode { node, .. } => {
            document.blocks_within(*node).any(|node| is_caption(node))
        }
        _ => false,
    }
}

pub(super) fn changes_caption_numbers(
    before: &Document,
    after: &Document,
    operation: &Operation,
) -> bool {
    let number = |document: &Document, id: Id| {
        let node = document.node(id)?;
        node.caption_number().map(str::to_owned)
    };
    match operation {
        Operation::InsertText { node, .. } | Operation::DeleteText { node, .. } => {
            number(before, *node) != number(after, *node)
        }
        _ => may_change_captions(before, operation),
    }
}

pub(super) fn number_captions(builder: &mut Builder) {
    let written: Vec<(Id, String)> = builder
        .document()
        .blocks()
        .filter_map(|node| Some((node.id, node.caption_number()?.to_owned())))
        .collect();
    for (index, (caption, digits)) in written.into_iter().enumerate() {
        let wanted = (index + 1).to_string();
        if digits != wanted {
            write_number(builder, caption, &digits, &wanted);
        }
    }
}

fn write_number(builder: &mut Builder, caption: Id, digits: &str, wanted: &str) {
    let common = digits
        .bytes()
        .zip(wanted.bytes())
        .take_while(|(one, other)| one == other)
        .count();
    let at = |digits: usize| CharOffset((LABEL.len() + digits) as u32);
    let marks = builder
        .node(caption)
        .and_then(|node| node.text()?.marks_at(at(0)).map(Marks::without_object));
    let added = wanted.get(common..).unwrap_or_default();
    let added = Text::marked(added, marks.unwrap_or_default());
    let end = Position {
        node: caption,
        offset: at(digits.len()),
    };
    builder.insert_text(end, added);
    builder.cut(caption, at(common), end.offset);
}
