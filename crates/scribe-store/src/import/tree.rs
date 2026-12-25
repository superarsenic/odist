use super::LeftOut;
use super::element::Elements;
use super::row::FormerRow;
use crate::StoreError;
use scribe_core::{Id, MAX_CONTAINER_DEPTH, MAX_TABLE_DEPTH};
use serde_json::{Value, json};
use std::collections::HashMap;

const PARAGRAPH: &str = "paragraph";
const TABLE: &str = "table";
const ROW: &str = "row";
const CELL: &str = "cell";
const CALLOUT: &str = "callout";
const FOOTNOTE: &str = "footnote";
const PARTS_OF_TABLE: [&str; 3] = [TABLE, ROW, CELL];
const LEVELS_OF_A_TABLE: usize = 3;

#[derive(Default)]
pub(super) struct Tree {
    pub(super) blocks: Vec<Value>,
    pub(super) containers: Vec<Value>,
}

#[derive(Clone, Copy, Default)]
struct Outer<'a> {
    kind: Option<&'a str>,
    depth: usize,
    tables: usize,
}

struct Walk<'a> {
    rows: &'a [FormerRow],
    children: HashMap<Option<Id>, Vec<usize>>,
    elements: &'a mut Elements,
    tree: Tree,
    placed: usize,
}

fn is_custom(kind: &str) -> bool {
    kind != PARAGRAPH && !PARTS_OF_TABLE.contains(&kind) && kind != CALLOUT && kind != FOOTNOTE
}

impl Outer<'_> {
    fn holds_paragraphs(self) -> bool {
        self.kind != Some(TABLE) && self.kind != Some(ROW)
    }

    fn holds(self, kind: &str) -> bool {
        match kind {
            FOOTNOTE => self.kind.is_none(),
            ROW => self.kind == Some(TABLE),
            CELL => self.kind == Some(ROW),
            TABLE => {
                self.holds_paragraphs()
                    && self.tables < MAX_TABLE_DEPTH
                    && self.depth + LEVELS_OF_A_TABLE <= MAX_CONTAINER_DEPTH
            }
            _ => self.holds_paragraphs() && self.depth < MAX_CONTAINER_DEPTH,
        }
    }
}

fn empty_paragraph(parent: Option<Id>) -> Value {
    let mut paragraph = json!({ "id": Id::generate().to_string(), "style": "Body", "text": "" });
    if let Some(parent) = parent {
        paragraph["parent"] = parent.to_string().into();
    }
    paragraph
}

impl Walk<'_> {
    fn number(&self) -> usize {
        self.tree.blocks.len() + 1
    }

    fn visit(&mut self, index: usize, outer: Outer) {
        let rows = self.rows;
        let Some(row) = rows.get(index) else {
            return;
        };
        let inside = self.children.remove(&Some(row.id)).unwrap_or_default();
        let is_custom = is_custom(&row.kind);
        if row.kind == PARAGRAPH || (is_custom && inside.is_empty()) {
            if outer.holds_paragraphs() {
                self.add_block(row, is_custom);
            }
            return;
        }
        if !outer.holds(&row.kind) {
            return;
        }
        let blocks_before = self.tree.blocks.len();
        let containers_before = self.tree.containers.len();
        let container = self.elements.container(row, self.number());
        self.tree.containers.push(container);
        self.placed += 1;
        let within = Outer {
            kind: Some(&row.kind),
            depth: outer.depth + 1,
            tables: outer.tables + usize::from(row.kind == TABLE),
        };
        for child in &inside {
            self.visit(*child, within);
        }
        let holds_something = self.tree.blocks.len() > blocks_before;
        if !holds_something {
            self.tree.containers.truncate(containers_before);
            self.placed -= 1;
            if is_custom {
                self.add_block(row, true);
            }
            return;
        }
        let is_table = |index: &usize| rows.get(*index).is_some_and(|row| row.kind == TABLE);
        if row.kind == CELL && inside.iter().all(is_table) {
            self.tree.blocks.push(empty_paragraph(Some(row.id)));
        }
    }

    fn add_block(&mut self, row: &FormerRow, is_custom: bool) {
        let block = self.elements.block(row, is_custom, self.number());
        self.tree.blocks.push(block);
        self.placed += 1;
    }
}

pub(super) fn build(rows: &[FormerRow], elements: &mut Elements) -> Result<Tree, StoreError> {
    let mut children: HashMap<Option<Id>, Vec<usize>> = HashMap::new();
    for (index, row) in rows.iter().enumerate() {
        children.entry(row.parent).or_default().push(index);
    }
    let top = children.remove(&None).unwrap_or_default();
    let is_note = |index: &usize| rows.get(*index).is_some_and(|row| row.kind == FOOTNOTE);
    let (notes, text): (Vec<usize>, Vec<usize>) = top.into_iter().partition(is_note);
    let mut walk = Walk {
        rows,
        children,
        elements,
        tree: Tree::default(),
        placed: 0,
    };
    for index in text {
        walk.visit(index, Outer::default());
    }
    if walk.tree.blocks.is_empty() && (rows.is_empty() || !notes.is_empty()) {
        walk.tree.blocks.push(empty_paragraph(None));
    }
    for index in notes {
        walk.visit(index, Outer::default());
    }
    if walk.placed == 0 && !rows.is_empty() {
        return Err(StoreError::Unreadable("the paragraphs".to_owned()));
    }
    let (tree, lost) = (walk.tree, rows.len() - walk.placed);
    if lost > 0 {
        elements.left_out.push(LeftOut::WithoutPlace(lost));
    }
    Ok(tree)
}
