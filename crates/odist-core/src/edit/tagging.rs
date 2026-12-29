use super::builder::Builder;
use super::settling::settled;
use crate::tags::{TAG_SIGN, given_tags, renamed_tag, tag_key, written_tags};
use crate::{
    CharOffset, Document, Id, Node, NodeKind, Position, Selection, Text, Transaction, UndoGrouping,
    attribute,
};
use serde_json::Value;
use std::collections::HashSet;
use std::sync::Arc;

fn as_value(names: &[&str]) -> Option<Value> {
    let mut seen = HashSet::new();
    let names = names.iter().filter(|name| seen.insert(tag_key(name)));
    let names: Vec<Value> = names.map(|name| Value::from(*name)).collect();
    (!names.is_empty()).then_some(Value::Array(names))
}

pub fn taggable_at(document: &Document, selection: Selection) -> Option<&Arc<Node>> {
    let framed = |node: &&Arc<Node>| node.is_framed() && !node.is_field();
    let caret = selection.caret.node;
    let mut around = document.ancestors(caret);
    around.find(framed).or_else(|| document.node(caret))
}

pub fn give_tags(
    document: &Document,
    selection: Selection,
    to: Option<Id>,
    names: &[&str],
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    match to {
        Some(node) => builder.set_attribute(node, attribute::TAGS, as_value(names)),
        None => builder.set_detail(attribute::TAGS, as_value(names)),
    }
    builder.finish_keeping_selection()
}

pub fn complete_tag(
    document: &Document,
    selection: Selection,
    from: CharOffset,
    name: &str,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let caret = selection.caret;
    let text = document.node(caret.node).and_then(|node| node.text());
    let marks = text.and_then(|text| text.marks_at(from).cloned());
    let next = text.and_then(|text| text.as_str().chars().nth(caret.offset.0 as usize));
    let (space, step) = match next {
        Some(' ') => ("", 1),
        Some(next) if !next.is_alphanumeric() => ("", 0),
        _ => (" ", 0),
    };
    builder.cut(caret.node, from, caret.offset);
    let text = Text::marked(&format!("#{name}{space}"), marks.unwrap_or_default());
    let end = Position {
        node: caret.node,
        offset: CharOffset(from.0 + text.len().0 + step),
    };
    let at = Position {
        node: caret.node,
        offset: from,
    };
    builder.insert_text(at, text);
    builder.finish(UndoGrouping::Separate, end)
}

pub fn rename_tag(
    document: &Document,
    selection: Selection,
    former: &str,
    name: &str,
) -> Transaction {
    let former = tag_key(former);
    let mut builder = Builder::new(document, selection);
    let renamed = |given: Vec<&str>| {
        let new: Vec<_> = given
            .iter()
            .map(|given| renamed_tag(given, &former, name))
            .collect();
        let is_given = new.iter().any(Option::is_some);
        let names = given.iter().zip(&new);
        let names: Vec<&str> = names
            .map(|(given, new)| new.as_deref().unwrap_or(given))
            .collect();
        is_given.then(|| as_value(&names))
    };
    if let Some(value) = renamed(given_tags(document.details())) {
        builder.set_detail(attribute::TAGS, value);
    }
    let mut seen = HashSet::new();
    for block in document.blocks() {
        for node in document.path(block.id) {
            let node = document.node(node).filter(|node| seen.insert(node.id));
            if let Some(node) = node
                && let Some(value) = renamed(given_tags(&node.attributes))
            {
                builder.set_attribute(node.id, attribute::TAGS, value);
            }
        }
        let Some(text) = block.text() else {
            continue;
        };
        for tag in written_tags(text).into_iter().rev() {
            let renamed = renamed_tag(&tag.name, &former, name);
            let Some(renamed) = renamed.filter(|renamed| *renamed != *tag.name) else {
                continue;
            };
            let start = CharOffset(tag.from.0 + 1);
            let marks = text.marks_at(tag.from).cloned().unwrap_or_default();
            builder.cut(block.id, start, tag.to);
            let at = Position {
                node: block.id,
                offset: start,
            };
            builder.insert_text(at, Text::marked(&renamed, marks));
        }
    }
    builder.finish_keeping_selection()
}

fn tags_to_write(node: &Node) -> String {
    let written = node.text().map(written_tags).unwrap_or_default();
    let mut seen: HashSet<String> = written.iter().map(|tag| tag_key(&tag.name)).collect();
    let given = given_tags(&node.attributes).into_iter();
    let missing = given.filter(|name| seen.insert(tag_key(name)));
    let signed: Vec<String> = missing.map(|name| format!("{TAG_SIGN}{name}")).collect();
    signed.join(" ")
}

pub fn with_given_tags_in_text(document: &Document) -> Document {
    let first = document.first_block().map_or(Id::NIL, |node| node.id);
    let mut builder = Builder::new(document, Selection::at(Position::new(first, 0)));
    let mut seen = HashSet::new();
    for block in document.blocks() {
        let around: Vec<_> = document
            .ancestors(block.id)
            .filter(|node| node.id != block.id && seen.insert(node.id))
            .collect();
        for node in std::iter::once(block).chain(around) {
            let tags = tags_to_write(node);
            if tags.is_empty() {
                continue;
            }
            let paragraph = |parent| Node::paragraph(Text::plain(&tags)).inside(parent);
            if node.is_container() {
                let last = node.children().last().copied();
                let last = last.and_then(|last| document.node(last));
                if node.is_framed() && last.is_some() {
                    let after = last.map(|last| last.id);
                    builder.insert_nodes(after, vec![paragraph(Some(node.id))]);
                }
            } else if let Some(text) = node.text().filter(|_| node.kind == NodeKind::Paragraph) {
                let is_apart = text.as_str().chars().next_back();
                let is_apart = is_apart.is_none_or(char::is_whitespace);
                let gap = if is_apart { "" } else { " " };
                let end = Position {
                    node: node.id,
                    offset: text.len(),
                };
                builder.insert_text(end, Text::plain(&format!("{gap}{tags}")));
            } else {
                builder.insert_nodes(Some(node.id), vec![paragraph(node.parent)]);
            }
        }
    }
    document
        .apply(&builder.finish_keeping_selection())
        .unwrap_or_else(|_| document.clone())
}

pub fn without_tags(document: &Document) -> Document {
    let first = document.first_block().map_or(Id::NIL, |node| node.id);
    let mut builder = Builder::new(document, Selection::at(Position::new(first, 0)));
    let mut emptied = Vec::new();
    for block in document.blocks() {
        let Some(text) = block.text() else {
            continue;
        };
        let tags = written_tags(text);
        if tags.is_empty() {
            continue;
        }
        let mut letters: Vec<char> = text.as_str().chars().collect();
        for tag in tags.iter().rev() {
            let (mut from, mut to) = (tag.from.0 as usize, tag.to.0 as usize);
            let is_space = |at: usize| letters.get(at).is_some_and(|letter| *letter == ' ');
            if from > 0 && is_space(from - 1) {
                from -= 1;
            } else if from == 0 && is_space(to) {
                to += 1;
            }
            letters.drain(from..to);
            builder.cut(block.id, CharOffset(from as u32), CharOffset(to as u32));
        }
        if letters.iter().all(|letter| letter.is_whitespace()) {
            emptied.push(block.id);
        }
    }
    if emptied.len() < document.blocks().count() {
        builder.remove_whole(&emptied);
    }
    let removed = settled(document, builder.finish_keeping_selection());
    document
        .apply(&removed)
        .unwrap_or_else(|_| document.clone())
}
