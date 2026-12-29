use super::content::ContentOf;
use super::contents::{Listed, NestedEntry};
use super::goal::escaped_path;
use super::inline::{Letters, LineEnd, Writing, render};
use super::joined_blocks;
use super::lists::Lists;
use crate::asset::Assets;
use odist_core::Picture;
use odist_core::style::BoxStyleRef;
use odist_core::{
    ContentsEntry, Document, Id, InlineObject, ListKind, Look, Node, NodeKind, StyleSheet, Table,
    attribute, given_tags,
};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;

pub const DEFAULT_IMAGE_FOLDER: &str = "images";

const NOTE_CONTINUATION: &str = "    ";
const RULE: &str = "---\n";
const YAML_VALUES: [&str; 9] = ["true", "false", "null", "yes", "no", "on", "off", "y", "n"];
const SPACES_PER_LEVEL: usize = 2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MarkdownChoices {
    pub with_tags: bool,
    pub for_obsidian: bool,
}

pub fn to_markdown(
    document: &Document,
    sheet: &StyleSheet,
    images: &Assets,
    image_folder: &str,
) -> String {
    let listed = Listed::own(document, sheet);
    let choices = MarkdownChoices::default();
    markdown_with(document, sheet, images, image_folder, &listed, choices)
}

pub fn markdown_with(
    document: &Document,
    sheet: &StyleSheet,
    images: &Assets,
    image_folder: &str,
    listed: &Listed,
    choices: MarkdownChoices,
) -> String {
    let path = |(id, asset): (&String, &crate::Asset)| {
        let file = asset.file_name(id);
        (id.clone(), format!("{image_folder}/{file}"))
    };
    let source = Source {
        content: ContentOf::new(document, sheet),
        listed,
        choices,
        images: images.iter().map(path).collect(),
    };
    let mut out = String::new();
    if choices.with_tags {
        out += &front_matter(&given_tags(document.details()));
    }
    out += &source.markdown_of(&source.content.body(), true);
    out += &source.footnotes();
    out
}

struct Source<'a> {
    content: ContentOf<'a>,
    listed: &'a Listed,
    choices: MarkdownChoices,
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
    fn markdown_of(&self, items: &[&Arc<Node>], groups_quotes: bool) -> String {
        let mut parts = Parts::default();
        let mut index = 0;
        while let Some(node) = items.get(index) {
            if index > 0 && self.content.break_before(node).is_some() {
                parts.add(RULE);
            }
            let quotes = items
                .iter()
                .skip(index)
                .enumerate()
                .take_while(|(at, node)| {
                    self.content.is_quote(node)
                        && (*at == 0 || self.content.break_before(node).is_none())
                });
            let quotes = if groups_quotes { quotes.count() } else { 0 };
            if quotes > 0 {
                let quoted = items.get(index..index + quotes).unwrap_or_default();
                parts.add(&quote(&self.markdown_of(quoted, false)));
                index += quotes;
                continue;
            }
            if let Some(table) = self.content.document.table(node.id) {
                parts.add(&self.table(&table));
            } else if node.is_field() {
                parts.add(&self.field(node));
            } else if node.is_framed() {
                parts.add(&self.callout(node));
            } else if node.kind == NodeKind::Contents {
                parts.add(&self.contents(node));
            } else if node.kind == NodeKind::HorizontalLine {
                parts.add(RULE);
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
        let level = self.content.heading_level(node.style);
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
                let number = self.content.numbers.list_number(node.id);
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

    fn inline(&self, node: &Node, line_end: LineEnd) -> String {
        self.letters(
            &Letters::of(node, self.content.sheet, self.listed, self.choices),
            line_end,
        )
    }

    fn letters(&self, letters: &Letters, line_end: LineEnd) -> String {
        self.written(letters, line_end, line_end == LineEnd::Tag)
    }

    fn written(&self, letters: &Letters, line_end: LineEnd, is_in_a_table: bool) -> String {
        let writing = Writing {
            line_end,
            is_in_a_table,
            for_obsidian: self.choices.for_obsidian,
        };
        render(letters, writing, &|object| self.object(object))
    }

    fn object(&self, object: &InlineObject) -> String {
        let number = object
            .footnote()
            .and_then(|id| self.content.numbers.footnote(id));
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

    fn entry(&self, entry: &ContentsEntry, is_in_a_table: bool) -> String {
        let letters = Letters::plain(&entry.title, Look::default());
        let letters = match self.listed.goal_of(entry) {
            Some(goal) => letters.leading_to(goal),
            None => letters,
        };
        self.written(&letters, LineEnd::Space, is_in_a_table)
    }

    fn contents(&self, contents: &Node) -> String {
        let entries = self.listed.entries_of(contents).into_iter();
        let lines = entries.map(|NestedEntry { depth, entry }| {
            let indent = " ".repeat(depth * SPACES_PER_LEVEL);
            format!("{indent}- {}\n", self.entry(&entry, false))
        });
        lines.collect()
    }

    fn callout(&self, callout: &Node) -> String {
        let named = |name| callout.attributes.get(name).and_then(Value::as_str);
        let kind = named(attribute::CALLOUT_KIND).unwrap_or_default();
        let is_known = |kind: &BoxStyleRef| self.content.sheet.styles().boxes.contains(*kind);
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
        let label = self.content.sheet.resolved().callout(callout).label;
        let title = label.filter(|title| mark.is_empty() || **title != *usual_title);
        let items = self.content.items(callout.children().iter().copied());
        let content = self.markdown_of(&items, true);
        if self.choices.for_obsidian && !mark.is_empty() {
            let title = title.map_or_else(String::new, |title| {
                let title = Letters::plain(&title, Look::default());
                format!(" {}", self.letters(&title, LineEnd::Space))
            });
            return quote(&[mark.trim_end(), &title, "\n", &content].concat());
        }
        let title = title.map_or_else(String::new, |title| self.bold_line(&title));
        quote(&[mark, &title, &content].concat())
    }

    fn field(&self, field: &Node) -> String {
        let label = self.content.sheet.resolved().callout(field).label;
        let title = label.map_or_else(String::new, |label| self.bold_line(&label));
        let items = self.content.items(field.children().iter().copied());
        title + &self.markdown_of(&items, true)
    }

    fn bold_line(&self, text: &str) -> String {
        self.letters(&Letters::plain(text, Look::BOLD), LineEnd::Space) + "\n\n"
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
            self.content.document,
            &self.content.numbers,
            cell,
            "<br>",
            |node| match Picture::of_block(node) {
                Some(picture) => self.picture(&picture),
                None if node.kind == NodeKind::Contents => {
                    let entries = self.listed.entries_of(node).into_iter();
                    let entries = entries.map(|nested| self.entry(&nested.entry, true));
                    entries.collect::<Vec<_>>().join("<br>")
                }
                None => self.inline(node, LineEnd::Tag),
            },
        )
    }

    fn footnotes(&self) -> String {
        let mut out = String::new();
        let notes = self.content.document.notes();
        for note in notes.map_or(&[][..], |notes| notes.children()) {
            let Some(number) = self.content.numbers.footnote(*note) else {
                continue;
            };
            let children = self.content.document.siblings(Some(*note));
            let content = self.markdown_of(&self.content.items(children.iter().copied()), true);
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

fn front_matter(tags: &[&str]) -> String {
    if tags.is_empty() {
        return String::new();
    }
    let names = tags.iter().map(|name| {
        let is_a_value = YAML_VALUES
            .iter()
            .any(|value| value.eq_ignore_ascii_case(name));
        if is_a_value {
            format!("\"{name}\"")
        } else {
            (*name).to_owned()
        }
    });
    let names: Vec<String> = names.collect();
    format!("---\ntags: [{}]\n---\n\n", names.join(", "))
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
