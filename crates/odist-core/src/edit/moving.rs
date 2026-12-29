use super::builder::Builder;
use super::table_rows::Side;
use crate::{Document, Id, Place, Selection, Transaction};

struct Selected {
    parent: Option<Id>,
    first: usize,
    last: usize,
}

fn siblings(document: &Document, parent: Option<Id>) -> &[Id] {
    match parent {
        Some(_) => document.siblings(parent),
        None => document.body_roots(),
    }
}

fn selected(document: &Document, selection: Selection) -> Option<Selected> {
    if !document.holds_selection(selection) {
        return None;
    }
    let (start, end) = document.ordered(selection);
    let (from, to) = (document.path(start.node), document.path(end.node));
    let is_shared = |(one, other): &(&Id, &Id)| one == other;
    let shared = from.iter().zip(&to).take_while(is_shared).count();
    let depth = shared.min(from.len().min(to.len()).checked_sub(1)?);
    let parent = match depth.checked_sub(1) {
        Some(above) => Some(*from.get(above)?),
        None => None,
    };
    let holds_blocks = |id| document.node(id).is_some_and(|node| node.holds_blocks());
    if !parent.is_none_or(holds_blocks) {
        return None;
    }
    let siblings = siblings(document, parent);
    let index_of = |path: &[Id]| {
        let id = path.get(depth)?;
        siblings.iter().position(|sibling| sibling == id)
    };
    Some(Selected {
        parent,
        first: index_of(&from)?,
        last: index_of(&to)?,
    })
}

pub fn can_move_paragraphs(document: &Document, selection: Selection) -> bool {
    selected(document, selection).is_some()
}

pub fn move_paragraphs(document: &Document, selection: Selection, side: Side) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let Some(moved) = selected(document, selection) else {
        return builder.finish_keeping_selection();
    };
    let siblings = siblings(document, moved.parent);
    let before = |index: usize| siblings.get(index.checked_sub(1)?).copied();
    let (passed, after) = match side {
        Side::Before => (before(moved.first), siblings.get(moved.last).copied()),
        Side::After => (siblings.get(moved.last + 1).copied(), before(moved.first)),
    };
    if let Some(passed) = passed {
        let parent = moved.parent;
        builder.move_node(passed, Place { parent, after });
        if parent.is_none() {
            builder.ensure_trailing_paragraph();
        }
    }
    builder.finish_keeping_selection()
}
