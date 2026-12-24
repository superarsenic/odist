use super::inline::{Letters, LineEnd, render};
use super::joined_blocks;
use super::lists::Lists;
use crate::asset::Assets;
use crate::picture::Picture;
use scribe_core::style::BoxStyleRef;
use scribe_core::{
    Document, Id, InlineObject, ListKind, Look, Node, NodeKind, Numbers, ParagraphBreak, StyleRef,
    StyleSheet, Table, attribute,
};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;

pub const DEFAULT_IMAGE_FOLDER: &str = "images";

const NOTE_CONTINUATION: &str = "    ";
const RULE: &str = "---\n";

pub fn to_markdown(
    document: &Document,
    sheet: &StyleSheet,
    images: &Assets,
    image_folder: &str,
) -> String {
    let path = |(id, asset): (&String, &crate::Asset)| {
        let file = asset.file_name(id);
        (id.clone(), format!("{image_folder}/{file}"))
    };
    let source = Source {
        document,
        sheet,
        numbers: Numbers::of(document),
        images: images.iter().map(path).collect(),
    };
    let notes = document.notes();
    let body = document.roots().iter().copied();
    let body = body.filter(|id| notes.is_none_or(|notes| notes.id != *id));
    let mut out = source.markdown_of(&source.items(body), true);
    out += &source.footnotes();
    out
}

struct Source<'a> {
    document: &'a Document,
    sheet: &'a StyleSheet,
    numbers: Numbers,
    images: HashMap<String, String>,
}

#[derive(Default)]
struct Parts {
    out: String,
    lists: Lists,
    is_after_an_item: bool,
}

impl Parts {
    fn add(&mut self, part: &str) {
        if !part.is_empty() {
            self.separate();
            self.out.push_str(part);
        }
        self.lists.end();
        self.is_after_an_item = false;
    }

    fn separate(&mut self) {
        if !self.out.is_empty() {
            self.out.push('\n');
        }
    }
}

impl<'a> Source<'a> {
    fn items(&self, nodes: impl Iterator<Item = Id>) -> Vec<&'a Arc<Node>> {
        let mut items = Vec::new();
        for node in nodes.filter_map(|id| self.document.node(id)) {
            let is_frame = matches!(node.kind, NodeKind::Callout | NodeKind::Table);
            if node.is_container() && !is_frame {
                items.extend(self.items(node.children().iter().copied()));
            } else {
                items.push(node);
            }
        }
        items
    }

    fn markdown_of(&self, items: &[&Arc<Node>], groups_quotes: bool) -> String {
        let mut parts = Parts::default();
        let mut index = 0;
        while let Some(node) = items.get(index) {
            if index > 0 && self.break_before(node).is_some() {
                parts.add(RULE);
            }
            let quotes = items
                .iter()
                .skip(index)
                .enumerate()
                .take_while(|(at, node)| {
                    self.is_quote(node) && (*at == 0 || self.break_before(node).is_none())
                });
            let quotes = if groups_quotes { quotes.count() } else { 0 };
            if quotes > 0 {
                let quoted = items.get(index..index + quotes).unwrap_or_default();
                parts.add(&quote(&self.markdown_of(quoted, false)));
                index += quotes;
                continue;
            }
            if let Some(table) = self.document.table(node.id) {
                parts.add(&self.table(&table));
            } else if node.kind == NodeKind::Callout {
                parts.add(&self.callout(node));
            } else if let Some(picture) = Picture::of_block(node) {
                let shown = self.picture(&picture);
                let line = if shown.is_empty() { "" } else { "\n" };
                parts.add(&(shown + line));
            } else {
                self.add_block(&mut parts, node);
            }
            index += 1;
        }
        parts.out
    }

    fn add_block(&self, parts: &mut Parts, node: &Node) {
        let level = self.heading_level(node.style);
        let line_end = if level > 0 {
            LineEnd::Space
        } else {
            LineEnd::HardBreak
        };
        let content = self.inline(node, line_end);
        let list = node.list();
        let is_item = list.is_some_and(|item| item.kind != ListKind::Continuation);
        if content.is_empty() && !is_item {
            if list.is_none() {
                parts.lists.end();
            }
            return;
        }
        if !(is_item && parts.is_after_an_item) {
            parts.separate();
        }
        parts.is_after_an_item = is_item;
        match list {
            Some(item) => {
                let number = self.numbers.list_number(node.id);
                parts.out += &parts.lists.prefix(item, number);
            }
            None => parts.lists.end(),
        }
        if level > 0 {
            parts.out += &"#".repeat(usize::from(level));
            parts.out.push(' ');
        }
        parts.out += &parts.lists.indented(&content);
        parts.out.push('\n');
    }

    fn break_before(&self, node: &Node) -> Option<ParagraphBreak> {
        let is_frame = matches!(node.kind, NodeKind::Callout | NodeKind::Table);
        let mut around = self.document.ancestors(node.id);
        let is_in_the_flow = around.all(|holder| holder.is_unknown());
        let may_break = is_in_the_flow && (is_frame || node.parent.is_none());
        node.own_break().filter(|_| may_break)
    }

    fn base_of(&self, style: StyleRef) -> StyleRef {
        self.sheet.resolved().built_in_base(style)
    }

    fn is_quote(&self, node: &Node) -> bool {
        !node.is_container() && self.base_of(node.style) == StyleRef::Quote
    }

    fn heading_level(&self, style: StyleRef) -> u8 {
        match self.base_of(style) {
            StyleRef::Title => 1,
            base => base.heading_level(),
        }
    }

    fn inline(&self, node: &Node, line_end: LineEnd) -> String {
        self.letters(&Letters::of(node, self.sheet), line_end)
    }

    fn letters(&self, letters: &Letters, line_end: LineEnd) -> String {
        render(letters, line_end, &|object| self.object(object))
    }

    fn object(&self, object: &InlineObject) -> String {
        let number = object.footnote().and_then(|id| self.numbers.footnote(id));
        match number {
            Some(number) => format!("[^{number}]"),
            None => Picture::of_object(object).map_or_else(String::new, |held| self.picture(&held)),
        }
    }

    fn picture(&self, picture: &Picture) -> String {
        let letters = Letters::plain(&picture.description, Look::default());
        let label = self.letters(&letters, LineEnd::Space);
        match self.images.get(&picture.asset) {
            Some(path) => format!("![{label}](<{}>)", escaped_path(path)),
            None => label,
        }
    }

    fn callout(&self, callout: &Node) -> String {
        let named = |name| callout.attributes.get(name).and_then(Value::as_str);
        let kind = named(attribute::CALLOUT_KIND).unwrap_or_default();
        let is_known = |kind: &BoxStyleRef| self.sheet.styles().boxes.contains(*kind);
        let kind = match BoxStyleRef::from_name(kind) {
            None if !kind.is_empty() => None,
            kind => Some(kind.filter(is_known).unwrap_or_default()),
        };
        let (mark, usual_title) = match kind {
            Some(BoxStyleRef::Note) => ("[!NOTE]\n", "Note"),
            Some(BoxStyleRef::Tip) => ("[!TIP]\n", "Tip"),
            Some(BoxStyleRef::Warning) => ("[!WARNING]\n", "Warning"),
            _ => ("", ""),
        };
        let label = self.sheet.resolved().callout(callout).label;
        let title = label.filter(|title| mark.is_empty() || **title != *usual_title);
        let title = title.map_or_else(String::new, |title| {
            self.letters(&Letters::plain(&title, Look::BOLD), LineEnd::Space) + "\n\n"
        });
        let items = self.items(callout.children().iter().copied());
        let content = self.markdown_of(&items, true);
        quote(&[mark, &title, &content].concat())
    }

    fn table(&self, table: &Table) -> String {
        let mut out = String::new();
        for row in 0..table.row_count() {
            let mut cells = table.cells_of_row(row).iter().peekable();
            out.push('|');
            for column in 0..table.column_count() {
                let cell = cells.next_if(|cell| cell.place.column == column);
                let content = cell.map_or_else(String::new, |cell| self.cell(cell.id));
                out.push(' ');
                out += &content;
                out += if content.is_empty() { "|" } else { " |" };
            }
            out.push('\n');
            if row == 0 {
                out.push('|');
                out += &" --- |".repeat(table.column_count());
                out.push('\n');
            }
        }
        out
    }

    fn cell(&self, cell: Id) -> String {
        joined_blocks(
            self.document,
            &self.numbers,
            cell,
            "<br>",
            |node| match Picture::of_block(node) {
                Some(picture) => self.picture(&picture),
                None => self.inline(node, LineEnd::Tag),
            },
        )
    }

    fn footnotes(&self) -> String {
        let mut out = String::new();
        let notes = self.document.notes();
        for note in notes.map_or(&[][..], |notes| notes.children()) {
            let Some(number) = self.numbers.footnote(*note) else {
                continue;
            };
            let children = self.document.siblings(Some(*note));
            let content = self.markdown_of(&self.items(children.iter().copied()), true);
            out += &format!("\n[^{number}]:");
            out += if content.is_empty() { "\n" } else { " " };
            for (index, line) in content.split_inclusive('\n').enumerate() {
                if index > 0 && line != "\n" {
                    out += NOTE_CONTINUATION;
                }
                out += line;
            }
        }
        out
    }
}

fn quote(text: &str) -> String {
    let lines = text.split_inclusive('\n');
    lines
        .map(|line| match line {
            "\n" => ">\n".to_owned(),
            line => format!("> {line}"),
        })
        .collect()
}

fn escaped_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for letter in path.chars() {
        match letter {
            '<' | '>' | '\\' => out.extend(['\\', letter]),
            '%' => out += "%25",
            _ => out.push(letter),
        }
    }
    out
}
