use super::builder::{Builder, plain_style};
use super::pictures::place_on_own_lines;
use crate::{
    Document, Id, MAX_HEADING_LEVEL, Node, NodeKind, Position, Selection, StyleRef, Transaction,
    UndoGrouping, attribute,
};

const DRAWN_WITH: [char; 2] = ['-', '_'];
const FEWEST_TYPED: usize = 3;

pub fn horizontal_line_at(document: &Document, selection: Selection) -> Option<Id> {
    let node = document.node(selection.caret.node)?;
    (selection.is_empty() && node.kind == NodeKind::HorizontalLine).then_some(node.id)
}

pub fn insert_horizontal_line(
    document: &Document,
    selection: Selection,
    is_followed_by_body: &dyn Fn(StyleRef) -> bool,
) -> Transaction {
    let line = Node::horizontal_line();
    insert_without_text(document, selection, line, is_followed_by_body)
}

pub fn contents_at(document: &Document, selection: Selection) -> Option<Id> {
    let node = document.node(selection.caret.node)?;
    (selection.is_empty() && node.kind == NodeKind::Contents).then_some(node.id)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContentsSetting {
    Levels(u8),
    OfProject(bool),
    ChapterTitles(bool),
    PageNumbers(bool),
}

pub fn set_contents(
    document: &Document,
    selection: Selection,
    setting: ContentsSetting,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    if let Some(id) = contents_at(document, selection) {
        let (name, value) = match setting {
            ContentsSetting::Levels(levels) => {
                let levels = levels.clamp(1, MAX_HEADING_LEVEL);
                (attribute::CONTENTS_LEVELS, Some(levels.into()))
            }
            ContentsSetting::PageNumbers(is_on) => (
                attribute::CONTENTS_PAGE_NUMBERS,
                (!is_on).then(|| false.into()),
            ),
            ContentsSetting::ChapterTitles(is_on) => (
                attribute::CONTENTS_CHAPTER_TITLES,
                (!is_on).then(|| false.into()),
            ),
            ContentsSetting::OfProject(is_on) => {
                (attribute::CONTENTS_OF_PROJECT, is_on.then(|| true.into()))
            }
        };
        builder.set_attribute(id, name, value);
    }
    builder.finish_keeping_selection()
}

pub fn insert_contents(
    document: &Document,
    selection: Selection,
    is_followed_by_body: &dyn Fn(StyleRef) -> bool,
) -> Transaction {
    let contents = Node::contents();
    insert_without_text(document, selection, contents, is_followed_by_body)
}

fn insert_without_text(
    document: &Document,
    selection: Selection,
    block: Node,
    is_followed_by_body: &dyn Fn(StyleRef) -> bool,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    if !document.holds_selection(selection) {
        return builder.finish_keeping_selection();
    }
    let caret = builder.delete_selected();
    let Some(beside) = builder.node(caret.node) else {
        return builder.finish_keeping_selection();
    };
    let block = block.styled(style_beside(document, &beside));
    let caret = place_on_own_lines(&mut builder, caret, vec![block], is_followed_by_body);
    builder.finish(UndoGrouping::Separate, caret)
}

pub(super) fn is_typed_line(document: &Document, node: &Node, caret: Position) -> bool {
    let Some(text) = node.text().filter(|_| node.kind == NodeKind::Paragraph) else {
        return false;
    };
    let is_plain = node.style == StyleRef::Quote || node.style == plain_style(document, node);
    let typed = text.as_str();
    let is_drawn = |sign: char| typed.chars().all(|character| character == sign);
    is_plain
        && node.list().is_none()
        && caret.offset.0 == node.text_length()
        && typed.len() >= FEWEST_TYPED
        && DRAWN_WITH.into_iter().any(is_drawn)
}

pub(super) fn draw_typed_line(
    document: &Document,
    selection: Selection,
    typed: &Node,
    is_followed_by_body: &dyn Fn(StyleRef) -> bool,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let following = builder.split(selection.caret, is_followed_by_body);
    let line = Node {
        style: style_beside(document, typed),
        attributes: typed.attributes.clone(),
        annotations: typed.annotations.clone(),
        ..Node::horizontal_line().inside(typed.parent)
    };
    builder.insert_nodes(Some(typed.id), vec![line]);
    builder.remove_node(typed.id);
    builder.finish(UndoGrouping::Separate, following)
}

fn style_beside(document: &Document, node: &Node) -> StyleRef {
    if node.style == StyleRef::Quote {
        StyleRef::Quote
    } else {
        plain_style(document, node)
    }
}
