use crate::command::REGISTER_PREFIX;
use crate::host::Host;
use crate::steps::Steps;
use crate::view::is_line_space;
use odist_core::edit;
use odist_core::{
    AnnotationSet, Content, Document, DocumentParts, Id, Node, NodeKind, Position, Selection,
    Table, TableExtent, Text,
};
use std::collections::HashMap;
use std::sync::Arc;

pub(crate) const BLACK_HOLE: char = '_';
const CLIPBOARDS: [char; 2] = ['+', '*'];
const LAST_YANK: char = '0';
const SMALL_DELETION: char = '-';
const NEWEST_DELETION: char = '1';
const OLDER_DELETIONS: [(char, char); 8] = [
    ('9', '8'),
    ('8', '7'),
    ('7', '6'),
    ('6', '5'),
    ('5', '4'),
    ('4', '3'),
    ('3', '2'),
    ('2', '1'),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Characters,
    Lines,
    Paragraphs,
}

#[derive(Clone, Debug)]
pub struct Register {
    pub fragment: Document,
    pub shape: Shape,
    pub extent: Option<TableExtent>,
}

impl Register {
    pub fn of(fragment: Document, shape: Shape) -> Self {
        Self {
            fragment,
            shape,
            extent: None,
        }
    }

    pub fn ends_with_space(&self) -> bool {
        ends_with_space(&self.fragment)
    }

    pub fn holds_only_a_table(&self) -> bool {
        self.only_table().is_some()
    }

    pub fn holds_one_cell(&self) -> bool {
        self.only_table()
            .is_some_and(|table| table.row_count() == 1 && table.column_count() == 1)
    }

    fn only_table(&self) -> Option<Arc<Table>> {
        match self.fragment.body_roots() {
            [only] => self.fragment.table(*only),
            _ => None,
        }
    }

    fn is_large(&self) -> bool {
        self.shape != Shape::Characters || self.fragment.block_count() > 1
    }
}

#[derive(Clone, Debug, Default)]
pub struct Registers {
    unnamed: Option<Register>,
    clipboard: Option<Register>,
    named: HashMap<char, Register>,
    has_news: bool,
}

impl Registers {
    pub fn keep_macro(&mut self, name: char, keys: &str) {
        let slot = name.to_ascii_lowercase();
        let earlier = self.named.get(&slot).filter(|_| name != slot);
        let mut text = earlier.map_or_else(String::new, |held| held.fragment.plain_text());
        text.push_str(keys);
        let node = Node::paragraph(Text::plain(&text));
        let parts = DocumentParts::in_order(Id::generate(), vec![node]);
        if let Ok(fragment) = Document::from_parts(parts) {
            let register = Register::of(fragment, Shape::Characters);
            self.named.insert(slot, register);
        }
    }

    pub fn store(
        &mut self,
        host: &mut dyn Host,
        name: Option<char>,
        value: Register,
        is_deleted: bool,
    ) {
        self.has_news = true;
        match name {
            Some(BLACK_HOLE) => return,
            Some(name) if name.is_ascii_uppercase() => {
                let name = name.to_ascii_lowercase();
                let kept = match self.named.remove(&name) {
                    Some(kept) => joined(&kept, value),
                    None => value,
                };
                self.unnamed = Some(kept.clone());
                self.named.insert(name, kept);
                return;
            }
            Some(name) if CLIPBOARDS.contains(&name) => {
                host.write_clipboard(&value.fragment);
                self.clipboard = Some(value.clone());
            }
            Some(name) if name != REGISTER_PREFIX => {
                self.named.insert(name, value.clone());
            }
            _ if !is_deleted => {
                self.named.insert(LAST_YANK, value.clone());
            }
            _ if value.is_large() => {
                for (older, newer) in OLDER_DELETIONS {
                    if let Some(moved) = self.named.get(&newer).cloned() {
                        self.named.insert(older, moved);
                    }
                }
                self.named.insert(NEWEST_DELETION, value.clone());
            }
            _ => {
                self.named.insert(SMALL_DELETION, value.clone());
            }
        }
        self.unnamed = Some(value);
    }

    pub fn to_put(&self, host: &mut dyn Host, name: Option<char>) -> Option<Register> {
        match name {
            None | Some(REGISTER_PREFIX) => self.unnamed.clone(),
            Some(name) if CLIPBOARDS.contains(&name) => {
                let Some(copied) = host.read_clipboard() else {
                    host.show_message("The clipboard holds no text");
                    return None;
                };
                let is_own = |own: &&Register| own.fragment.plain_text() == copied.plain_text();
                let own = self.clipboard.as_ref().filter(is_own).cloned();
                Some(own.unwrap_or_else(|| Register::of(copied, Shape::Characters)))
            }
            Some(name) => {
                let held = self.named.get(&name.to_ascii_lowercase()).cloned();
                if held.is_none() {
                    host.show_message(&format!("Nothing in register {name}"));
                }
                held
            }
        }
    }

    pub fn take_news(&mut self) -> bool {
        std::mem::take(&mut self.has_news)
    }

    pub fn fragments(&self) -> impl Iterator<Item = &Document> {
        let registers = self.named.values();
        registers
            .chain(&self.unnamed)
            .chain(&self.clipboard)
            .map(|register| &register.fragment)
    }
}

pub fn is_macro_name(name: char) -> bool {
    name.is_ascii_alphanumeric()
}

fn ends_with_space(document: &Document) -> bool {
    let last = document.last_block().and_then(|node| node.text());
    last.and_then(|text| text.as_str().chars().next_back())
        .is_none_or(is_line_space)
}

pub(crate) fn with_new_id(node: &Node) -> Node {
    Node {
        id: Id::generate(),
        ..node.clone()
    }
}

pub(crate) fn emptied(fragment: &Document) -> Node {
    let first = fragment
        .first_block()
        .filter(|node| node.parent.is_none() && node.kind == NodeKind::Paragraph);
    match first {
        Some(first) => Node {
            content: Content::Text(Text::default()),
            annotations: AnnotationSet::default(),
            ..with_new_id(first)
        },
        None => Node::paragraph(Text::default()),
    }
}

fn joined(first: &Register, second: Register) -> Register {
    let Some(last) = first.fragment.last_block() else {
        return second;
    };
    let mut end = Position::new(last.id, last.text_length());
    let mut steps = Steps::from(&first.fragment);
    let shape = match (first.shape, second.shape) {
        (Shape::Characters, Shape::Characters) => Shape::Characters,
        (Shape::Lines, Shape::Lines) => Shape::Lines,
        _ => Shape::Paragraphs,
    };
    if shape == Shape::Paragraphs {
        let opened = emptied(&second.fragment);
        let start = Position::new(opened.id, 0);
        steps.take(|document| {
            let beside = document.body_roots().last().copied().unwrap_or(end.node);
            let at = Selection::at(Position::new(beside, 0));
            edit::insert_blocks(document, at, Some(end.node), vec![opened])
        });
        end = start;
    } else if shape == Shape::Lines && !first.ends_with_space() {
        steps.take(|document| edit::insert_text(document, Selection::at(end), " "));
        end = steps.caret().unwrap_or(end);
    }
    steps.take(|document| {
        let pasted = edit::paste_fragment(document, Selection::at(end), &second.fragment);
        edit::settled(document, pasted)
    });
    Register::of(steps.document().clone(), shape)
}

#[cfg(test)]
mod tests {
    use super::{Register, Shape, joined};
    use odist_core::{Document, DocumentParts, Id, Node, StyleRef, Text};

    fn copied_caption(text: &str) -> Register {
        let caption = Node::paragraph(Text::plain(text)).styled(StyleRef::Caption);
        let parts = DocumentParts::in_order(Id::generate(), vec![caption]);
        Register::of(Document::from_parts(parts).unwrap(), Shape::Paragraphs)
    }

    #[test]
    fn captions_added_to_a_register_are_numbered_on() {
        let first = copied_caption("Table 1: Rivers");
        let both = joined(&first, copied_caption("Table 1: Lakes"));
        let texts: Vec<&str> = both
            .fragment
            .paragraphs()
            .filter_map(|node| Some(node.text()?.as_str()))
            .filter(|text| !text.is_empty())
            .collect();
        assert_eq!(texts, ["Table 1: Rivers", "Table 2: Lakes"]);
    }

    #[test]
    fn a_heading_added_to_a_register_stays_a_heading() {
        let heading = Node::paragraph(Text::plain("Lakes")).styled(StyleRef::Heading(2));
        let parts = DocumentParts::in_order(Id::generate(), vec![heading]);
        let second = Register::of(Document::from_parts(parts).unwrap(), Shape::Paragraphs);
        let both = joined(&copied_caption("Rivers"), second);
        let last = both.fragment.last_block().unwrap();
        assert_eq!(last.text().unwrap().as_str(), "Lakes");
        assert_eq!(last.style, StyleRef::Heading(2));
    }
}
