use super::builder::Builder;
use crate::{
    CharOffset, Document, ListItem, ListKind, MAX_HEADING_LEVEL, Node, NodeKind, Position,
    Selection, StyleRef, Transaction, UndoGrouping, attribute,
};
use std::sync::Arc;

const MOST_DIGITS: usize = 4;
const LONGEST_TYPED_FORMAT: u32 = MAX_HEADING_LEVEL as u32 + 1;

fn selected_paragraphs(document: &Document, selection: Selection) -> Vec<&Arc<Node>> {
    let spans = document.selected_spans(selection).into_iter();
    spans
        .filter_map(|span| document.node(span.node))
        .filter(|node| node.kind == NodeKind::Paragraph)
        .collect()
}

fn change_lists(
    document: &Document,
    selection: Selection,
    change: impl Fn(Option<ListItem>) -> Option<ListItem>,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    for paragraph in selected_paragraphs(document, selection) {
        let before = paragraph.list();
        let after = change(before);
        if after != before {
            let value = after.map(ListItem::to_attribute);
            builder.set_attribute(paragraph.id, attribute::LIST, value);
        }
    }
    builder.finish_keeping_selection()
}

pub fn is_list(document: &Document, selection: Selection, kind: ListKind) -> bool {
    let paragraphs = selected_paragraphs(document, selection);
    let is_of_the_kind = |node: &Arc<Node>| node.list().is_some_and(|item| item.kind == kind);
    !paragraphs.is_empty() && paragraphs.into_iter().all(is_of_the_kind)
}

pub fn toggle_list(document: &Document, selection: Selection, kind: ListKind) -> Transaction {
    if is_list(document, selection, kind) {
        return remove_list(document, selection);
    }
    change_lists(document, selection, |item| {
        let started = ListItem::new(kind, item.map_or(0, |item| item.level));
        Some(item.filter(|item| item.kind == kind).unwrap_or(started))
    })
}

pub fn remove_list(document: &Document, selection: Selection) -> Transaction {
    change_lists(document, selection, |_| None)
}

pub fn can_change_list_level(document: &Document, selection: Selection, steps: i32) -> bool {
    selected_paragraphs(document, selection)
        .into_iter()
        .filter_map(|node| node.list())
        .any(|item| item.moved_by(steps) != item)
}

pub fn change_list_level(document: &Document, selection: Selection, steps: i32) -> Transaction {
    change_lists(document, selection, |item| {
        item.map(|item| item.moved_by(steps))
    })
}

pub fn toggle_checked(document: &Document, selection: Selection) -> Transaction {
    let checked = selected_paragraphs(document, selection)
        .into_iter()
        .filter_map(|node| node.list())
        .any(|item| item.kind == ListKind::Task && !item.checked);
    change_lists(document, selection, |item| {
        item.map(|item| match item.kind {
            ListKind::Task => ListItem { checked, ..item },
            _ => item,
        })
    })
}

pub fn set_list_start(
    document: &Document,
    selection: Selection,
    start: Option<u16>,
) -> Transaction {
    let (first, _) = document.ordered(selection);
    let start = start.filter(|start| *start > 0);
    let change = change_lists(document, Selection::at(first), |item| {
        item.map(|item| match item.kind {
            ListKind::Number => ListItem { start, ..item },
            _ => item,
        })
    });
    Transaction {
        selection_before: Some(selection),
        selection_after: Some(selection),
        ..change
    }
}

fn typed_list(marker: &str) -> Option<ListItem> {
    match marker {
        "-" | "*" => return Some(ListItem::new(ListKind::Bullet, 0)),
        "[]" | "[ ]" => return Some(ListItem::new(ListKind::Task, 0)),
        "[x]" | "[X]" => {
            return Some(ListItem {
                checked: true,
                ..ListItem::new(ListKind::Task, 0)
            });
        }
        _ => {}
    }
    let digits = marker.strip_suffix(['.', ')'])?;
    let is_number = digits.len() <= MOST_DIGITS && digits.bytes().all(|byte| byte.is_ascii_digit());
    let number: u16 = digits.parse().ok().filter(|_| is_number)?;
    (number > 0).then_some(ListItem {
        start: (number > 1).then_some(number),
        ..ListItem::new(ListKind::Number, 0)
    })
}

fn typed_style(marker: &str) -> Option<StyleRef> {
    if marker == ">" {
        return Some(StyleRef::Quote);
    }
    let is_heading = !marker.is_empty() && marker.bytes().all(|byte| byte == b'#');
    let level = u8::try_from(marker.len()).ok().filter(|_| is_heading)?;
    (level <= MAX_HEADING_LEVEL).then_some(StyleRef::Heading(level))
}

fn typed_marker(node: &Node, caret: Position) -> Option<String> {
    if node.kind != NodeKind::Paragraph || caret.offset.0 > LONGEST_TYPED_FORMAT {
        return None;
    }
    let typed = node.text()?.slice(CharOffset(0), caret.offset)?;
    typed.as_str().strip_suffix(' ').map(str::to_owned)
}

pub fn start_typed_format(
    document: &Document,
    selection: Selection,
    is_followed_by_body: &dyn Fn(StyleRef) -> bool,
) -> Transaction {
    let mut builder = Builder::tracking(document, selection);
    let caret = selection.caret;
    let node = document.node(caret.node).filter(|_| selection.is_empty());
    let typed = node.and_then(|node| Some((node, typed_marker(node, caret)?)));
    let Some((node, marker)) = typed else {
        return builder.finish_keeping_selection();
    };
    let current = node.list();
    let style = typed_style(&marker).filter(|_| node.style == StyleRef::Body);
    if let Some(style) = style.filter(|style| current.is_none() || *style == StyleRef::Quote) {
        let kept = builder.erase(node.id, CharOffset(0), caret.offset);
        builder.set_style(node.id, style);
        return builder.finish(UndoGrouping::Separate, Position::new(node.id, kept));
    }
    let may_start = |started: &ListItem| match current.map(|item| item.kind) {
        None => true,
        Some(kind) => kind == ListKind::Bullet && started.kind == ListKind::Task,
    };
    let started = typed_list(&marker).filter(may_start);
    let Some(started) = started.filter(|_| !is_followed_by_body(node.style)) else {
        return builder.finish_keeping_selection();
    };
    let item = ListItem {
        level: current.map_or(0, |item| item.level),
        ..started
    };
    let kept = builder.erase(node.id, CharOffset(0), caret.offset);
    builder.set_attribute(node.id, attribute::LIST, Some(item.to_attribute()));
    builder.finish(UndoGrouping::Separate, Position::new(node.id, kept))
}
