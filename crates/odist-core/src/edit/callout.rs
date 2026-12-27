use super::breaks::break_before;
use super::builder::{Builder, has_room_for_tree};
use super::formatting::text_columns_of;
use super::fragment::within_one_part;
use super::table_rows::Side;
use crate::structure::may_hold;
use crate::style::{BoxStyleRef, one_line};
use crate::{
    ColorChoice, Document, Id, Node, NodeKind, Place, Position, Selection, Transaction,
    UndoGrouping, attribute,
};
use std::sync::Arc;

fn callout_holding<'a>(document: &'a Document, node: &Node) -> Option<&'a Arc<Node>> {
    document
        .node(node.parent?)
        .filter(|holder| holder.kind == NodeKind::Callout)
}

pub(super) fn callout_started_by(document: &Document, node: &Node) -> Option<Id> {
    callout_holding(document, node)
        .filter(|callout| callout.children().first() == Some(&node.id))
        .map(|callout| callout.id)
}

pub(super) fn callout_ended_by(document: &Document, node: &Node) -> Option<Id> {
    callout_holding(document, node)
        .filter(|callout| callout.children().last() == Some(&node.id))
        .map(|callout| callout.id)
}

pub(super) fn continues_from_callout(document: &Document, previous: &Node, next: &Node) -> bool {
    let are_paragraphs = [previous, next]
        .into_iter()
        .all(|node| node.kind == NodeKind::Paragraph);
    let mut parent = previous.parent;
    while let Some(holder) = parent
        .filter(|_| parent != next.parent)
        .and_then(|id| document.node(id))
        .filter(|holder| holder.kind == NodeKind::Callout)
    {
        parent = holder.parent;
    }
    are_paragraphs && parent == next.parent
}

pub(super) fn unwrap_callout(builder: &mut Builder, id: Id) {
    let Some(callout) = builder.node(id) else {
        return;
    };
    let is_in_the_flow = callout.parent.is_none();
    let carried = |name| callout.attributes.get(name).filter(|_| is_in_the_flow);
    let mut after = id;
    for (index, child) in callout.children().iter().copied().enumerate() {
        let place = Place {
            parent: callout.parent,
            after: Some(after),
        };
        builder.move_node(child, place);
        if carries_layout(builder.document(), child) {
            let columns = carried(attribute::COLUMNS).cloned();
            let own_break = carried(attribute::BREAK).filter(|_| index == 0).cloned();
            builder.set_attribute(child, attribute::COLUMNS, columns);
            builder.set_attribute(child, attribute::BREAK, own_break);
        }
        let blocks: Vec<Id> = builder
            .document()
            .blocks_within(child)
            .map(|node| node.id)
            .collect();
        for block in blocks {
            builder.add_annotations(block, &callout.annotations);
        }
        after = child;
    }
    builder.remove_node(id);
}

pub(super) fn leave_callout(builder: &mut Builder, callout: Id, block: Id) {
    let Some(callout) = builder.node(callout) else {
        return;
    };
    if callout.children() == [block] {
        unwrap_callout(builder, callout.id);
        return;
    }
    let place = Place {
        parent: callout.parent,
        after: Some(callout.id),
    };
    builder.move_node(block, place);
    let columns = callout
        .attributes
        .get(attribute::COLUMNS)
        .filter(|_| callout.parent.is_none())
        .cloned();
    builder.set_attribute(block, attribute::COLUMNS, columns);
}

fn carries_layout(document: &Document, id: Id) -> bool {
    document
        .node(id)
        .is_some_and(|node| !(node.is_unknown() && node.is_container()))
}

fn shared_holder(document: &Document, one: Id, other: Id) -> Option<&Arc<Node>> {
    document
        .ancestors(one)
        .find(|node| node.holds_blocks() && (one == other || document.is_within(other, node.id)))
}

pub fn callout_around(document: &Document, selection: Selection) -> Option<&Arc<Node>> {
    shared_holder(document, selection.caret.node, selection.anchor.node)
        .filter(|holder| holder.kind == NodeKind::Callout)
}

struct Boxable {
    holder: Option<Id>,
    items: Vec<Id>,
}

impl Boxable {
    fn of(document: &Document, selection: Selection) -> Option<Self> {
        let within = within_one_part(document, selection);
        if !document.holds_selection(selection) || !document.holds_selection(within) {
            return None;
        }
        let (start, end) = document.ordered(within);
        let last = document.node(end.node)?;
        let reaches_only_its_start =
            start.node != last.id && end.offset.0 == 0 && last.text_length() > 0;
        let last = if reaches_only_its_start {
            document.previous_block(last.id)?.id
        } else {
            last.id
        };
        let holder = shared_holder(document, start.node, last).map(|node| node.id);
        let siblings = document.siblings(holder);
        let index_of_item = |block: Id| {
            let is_around = |item: &Id| *item == block || document.is_within(block, *item);
            siblings.iter().position(is_around)
        };
        let items = siblings.get(index_of_item(start.node)?..=index_of_item(last)?)?;
        Some(Self {
            holder,
            items: items.to_vec(),
        })
    }

    fn fits_into_a_callout(&self, document: &Document) -> bool {
        let callout = Node::container(NodeKind::Callout);
        document.depth_inside(self.holder).is_ok_and(|depth| {
            let within = depth.inside(&callout);
            let mut items = self.items.iter();
            let may_enter = |item: &Id| {
                document
                    .node(*item)
                    .is_some_and(|node| may_hold(Some(&callout), &node.kind))
                    && has_room_for_tree(within, document, *item)
            };
            depth.has_room_for(&callout) && items.all(may_enter)
        })
    }
}

pub fn can_toggle_callout(document: &Document, selection: Selection) -> bool {
    callout_around(document, selection).is_some()
        || Boxable::of(document, selection).is_some_and(|items| items.fits_into_a_callout(document))
}

pub fn remove_callout(document: &Document, selection: Selection) -> Transaction {
    let mut builder = Builder::new(document, selection);
    if let Some(callout) = callout_around(document, selection) {
        unwrap_callout(&mut builder, callout.id);
    }
    builder.finish_keeping_selection()
}

pub fn has_callout_style(document: &Document, selection: Selection, style: BoxStyleRef) -> bool {
    callout_around(document, selection).is_some_and(|callout| {
        let kind = callout.attributes.get(attribute::CALLOUT_KIND);
        let kind = kind.and_then(|kind| kind.as_str());
        match kind.filter(|kind| !kind.is_empty()) {
            Some(kind) => kind == style.name(),
            None => style == BoxStyleRef::default(),
        }
    })
}

pub fn toggle_callout(
    document: &Document,
    selection: Selection,
    style: BoxStyleRef,
) -> Transaction {
    if has_callout_style(document, selection, style) {
        return remove_callout(document, selection);
    }
    let mut builder = Builder::new(document, selection);
    let kind = Some(style.name().into());
    if let Some(callout) = callout_around(document, selection) {
        builder.set_attribute(callout.id, attribute::CALLOUT_KIND, kind);
    } else if let Some(items) =
        Boxable::of(document, selection).filter(|items| items.fits_into_a_callout(document))
    {
        let callout = wrap_in_callout(&mut builder, &items);
        builder.set_attribute(callout, attribute::CALLOUT_KIND, kind);
    }
    builder.finish_keeping_selection()
}

fn wrap_in_callout(builder: &mut Builder, boxable: &Boxable) -> Id {
    let callout = Node::container(NodeKind::Callout).inside(boxable.holder);
    let id = callout.id;
    let document = builder.document().clone();
    let first = boxable.items.first().copied();
    let before = first.and_then(|first| document.place_of(first)?.after);
    let first_block = first.map(|first| {
        document
            .first_block_within(first)
            .map_or(first, |block| block.id)
    });
    builder.insert_nodes(before, vec![callout]);
    if let Some(block) = first_block.filter(|_| boxable.holder.is_none()) {
        let columns = text_columns_of(&document, block).map(Into::into);
        let own_break = break_before(&document, block).map(|kind| kind.name().into());
        builder.set_attribute(id, attribute::COLUMNS, columns);
        builder.set_attribute(id, attribute::BREAK, own_break);
    }
    let mut after = None;
    for item in &boxable.items {
        if carries_layout(&document, *item) {
            builder.set_attribute(*item, attribute::COLUMNS, None);
            builder.set_attribute(*item, attribute::BREAK, None);
        }
        let parent = Some(id);
        builder.move_node(*item, Place { parent, after });
        after = Some(*item);
    }
    id
}

pub fn set_callout_title(
    document: &Document,
    selection: Selection,
    callout: Id,
    title: &str,
    usual: Option<&str>,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let is_callout = document
        .node(callout)
        .is_some_and(|node| node.kind == NodeKind::Callout);
    if is_callout {
        let title = one_line(title).filter(|title| usual != Some(&**title));
        let value = title.map(|title| (*title).into());
        builder.set_attribute(callout, attribute::CALLOUT_TITLE, value);
    }
    builder.finish_keeping_selection()
}

pub fn set_callout_color(
    document: &Document,
    selection: Selection,
    color: Option<ColorChoice>,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    if let Some(callout) = callout_around(document, selection) {
        let value = color.map(|color| color.text().into());
        builder.set_attribute(callout.id, attribute::CALLOUT_COLOR, value);
    }
    builder.finish_keeping_selection()
}

pub fn insert_beside_callout(document: &Document, selection: Selection, side: Side) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let around = callout_around(document, selection);
    let Some((callout, place)) =
        around.and_then(|callout| Some((callout, document.place_of(callout.id)?)))
    else {
        return builder.finish_keeping_selection();
    };
    let after = match side {
        Side::Before => place.after,
        Side::After => Some(callout.id),
    };
    let added = Node::paragraph(crate::Text::default()).inside(place.parent);
    let id = added.id;
    builder.insert_nodes(after, vec![added]);
    if place.parent.is_none() {
        let columns = callout.attributes.get(attribute::COLUMNS).cloned();
        builder.set_attribute(id, attribute::COLUMNS, columns);
    }
    builder.finish(UndoGrouping::Separate, Position::new(id, 0))
}
