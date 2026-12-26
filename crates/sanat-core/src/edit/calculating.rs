use super::builder::{Builder, empty_paragraph};
use crate::calculation::{CellContent, Changed};
use crate::formula::{is_formula, moved_with_cells, stored_formula};
use crate::id_map::IdMap;
use crate::{
    CellPlace, CharOffset, Document, Id, Marks, Node, NodeKind, Operation, Position, Selection,
    Table, TableCell, Text, Transaction, UndoGrouping, attribute,
};
use std::cmp::Reverse;
use std::collections::HashSet;
use std::sync::Arc;

const SUM_ABOVE: &str = "SUM(ABOVE)";
const SUM_LEFT: &str = "SUM(LEFT)";

pub(super) fn may_change_formulas(document: &Document, operation: &Operation) -> bool {
    let brings_a_formula = match operation {
        Operation::InsertNode { node, .. } => node.formula().is_some(),
        Operation::SetAttribute { name, to, .. } => &**name == attribute::FORMULA && to.is_some(),
        _ => false,
    };
    let has_formulas = |node: &Arc<Node>| {
        let table = document.table(node.id);
        table.is_some_and(|table| !table.formulas().is_empty())
    };
    brings_a_formula
        || places_of(operation)
            .into_iter()
            .flatten()
            .any(|id| with_ancestors(document, id).any(has_formulas))
}

fn places_of(operation: &Operation) -> [Option<Id>; 2] {
    match operation {
        Operation::InsertText { node, .. } | Operation::DeleteText { node, .. } => {
            [Some(*node), None]
        }
        Operation::InsertNode { node, .. } | Operation::RemoveNode { node, .. } => {
            [Some(node.id), node.parent]
        }
        Operation::MoveNode {
            node, from_parent, ..
        } => [Some(*node), *from_parent],
        Operation::SetAttribute { node, name, .. } => {
            let matters = [
                attribute::FORMULA,
                attribute::HEADER,
                attribute::ROW_SPAN,
                attribute::COLUMN_SPAN,
            ];
            [matters.contains(&&**name).then_some(*node), None]
        }
        _ => [None, None],
    }
}

fn content_holders(operation: &Operation) -> [Option<Id>; 2] {
    match operation {
        Operation::InsertText { node, .. } | Operation::DeleteText { node, .. } => {
            [Some(*node), None]
        }
        Operation::InsertNode { node, .. } | Operation::RemoveNode { node, .. } => {
            [node.parent, None]
        }
        Operation::MoveNode {
            from_parent,
            to_parent,
            ..
        } => [*from_parent, *to_parent],
        _ => [None, None],
    }
}

fn held<'a>(
    ids: [Option<Id>; 2],
    before: &'a Document,
    after: &'a Document,
) -> impl Iterator<Item = (&'a Document, Id)> {
    ids.into_iter().flatten().filter_map(move |id| {
        let mut documents = [after, before].into_iter();
        let holder = documents.find(|document| document.node(id).is_some())?;
        Some((holder, id))
    })
}

fn with_ancestors(document: &Document, id: Id) -> impl Iterator<Item = &Arc<Node>> {
    document.node(id).into_iter().chain(document.ancestors(id))
}

#[derive(Default)]
struct Touched {
    cells_of_tables: IdMap<HashSet<Id>>,
    given_formulas: HashSet<Id>,
    changed_contents: HashSet<Id>,
}

impl Touched {
    fn by(operations: &[Operation], before: &Document, after: &Document) -> Self {
        let mut touched = Self::default();
        for operation in operations {
            if let Operation::SetAttribute { node, name, to, .. } = operation
                && &**name == attribute::FORMULA
                && to.is_some()
            {
                touched.given_formulas.insert(*node);
            }
            for (document, id) in held(places_of(operation), before, after) {
                touched.add(document, id);
            }
            for (document, id) in held(content_holders(operation), before, after) {
                let cells = with_ancestors(document, id).filter(|node| node.kind == NodeKind::Cell);
                touched.changed_contents.extend(cells.map(|cell| cell.id));
            }
        }
        touched
    }

    fn add(&mut self, document: &Document, id: Id) {
        let mut cell = None;
        for node in with_ancestors(document, id) {
            if node.kind == NodeKind::Cell {
                cell = Some(node.id);
            } else if node.kind == NodeKind::Table {
                let cells = self.cells_of_tables.entry(node.id).or_default();
                cells.extend(cell.take());
            }
        }
    }
}

struct TouchedTable {
    id: Id,
    cells: HashSet<Id>,
    keeps_its_shape: bool,
}

pub(super) fn settle_formulas(before: &Document, builder: &mut Builder) {
    let after = builder.document().clone();
    let touched = Touched::by(builder.operations(), before, &after);
    let mut tables = Vec::new();
    for (id, cells) in touched.cells_of_tables {
        let Some(table) = after.table(id).filter(|table| !table.formulas().is_empty()) else {
            continue;
        };
        let old = before.table(id);
        let keeps_its_shape = old.as_ref().is_some_and(|old| {
            Arc::ptr_eq(old, &table)
                || (old.cells() == table.cells()
                    && old.header_row_count() == table.header_row_count())
        });
        let formulas = table.formulas().iter().map(|formula| formula.cell.id);
        for cell in formulas.filter(|cell| !touched.given_formulas.contains(cell)) {
            if let Some(old) = before.table_at(cell) {
                let following = Following {
                    before,
                    after: &after,
                    old: &old,
                    table: &table,
                    keeps_its_shape,
                };
                following.follow(builder, cell, touched.changed_contents.contains(&cell));
            }
        }
        tables.push(TouchedTable {
            id,
            keeps_its_shape,
            cells,
        });
    }
    tables.sort_by_key(|table| Reverse(after.ancestors(table.id).count()));
    for touched in tables {
        let document = builder.document().clone();
        let Some(table) = document.table(touched.id) else {
            continue;
        };
        let keeps_its_mark =
            |cell: &Id| before.decimal_mark_of_cell(*cell) == document.decimal_mark_of_cell(*cell);
        let changed = if touched.keeps_its_shape && touched.cells.iter().all(keeps_its_mark) {
            Changed::Cells(&touched.cells)
        } else {
            Changed::Everything
        };
        for (cell, result) in document.changed_results(&table, &changed) {
            write_result(builder, cell, &result);
        }
    }
}

struct Following<'a> {
    before: &'a Document,
    after: &'a Document,
    old: &'a Table,
    table: &'a Table,
    keeps_its_shape: bool,
}

impl Following<'_> {
    fn follow(&self, builder: &mut Builder, cell: Id, is_replaced: bool) {
        let formula_in = |document: &Document| {
            let node = document.node(cell)?;
            node.formula().map(str::to_owned)
        };
        let formula = formula_in(self.after).filter(|_| self.old.cell(cell).is_some());
        let Some(formula) = formula.filter(|now| formula_in(self.before).as_ref() == Some(now))
        else {
            return;
        };
        if is_replaced {
            builder.set_attribute(cell, attribute::FORMULA, None);
        } else if !self.keeps_its_shape {
            let moved = moved_with_cells(&formula, self.old, self.table);
            builder.set_attribute(cell, attribute::FORMULA, Some(moved.into()));
        }
    }
}

fn write_result(builder: &mut Builder, cell: Id, result: &str) {
    let children = builder.document().siblings(Some(cell)).to_vec();
    let is_paragraph = |id: &Id| {
        let node = builder.document().node(*id);
        node.is_some_and(|node| node.kind == NodeKind::Paragraph)
    };
    let paragraph = children.iter().copied().find(is_paragraph);
    let paragraph = paragraph.unwrap_or_else(|| {
        let added = empty_paragraph(Some(cell));
        let id = added.id;
        builder.insert_nodes(None, vec![added]);
        id
    });
    for child in children.into_iter().rev().filter(|id| *id != paragraph) {
        builder.remove_tree(child);
    }
    let Some(node) = builder.node(paragraph) else {
        return;
    };
    let Some(text) = node.text().filter(|text| text.as_str() != result) else {
        return;
    };
    let marks = text.marks_at(CharOffset(0)).map(Marks::without_object);
    let end = Position::new(paragraph, text.len().0);
    builder.insert_text(end, Text::marked(result, marks.unwrap_or_default()));
    builder.cut(paragraph, CharOffset(0), end.offset);
}

fn cell_at(document: &Document, selection: Selection) -> Option<(Arc<Table>, TableCell)> {
    let table = document.table_around(selection)?;
    let cell = *document.cell_holding(&table, selection.caret.node)?;
    Some((table, cell))
}

fn holds_only_text(document: &Document, cell: Id) -> bool {
    let mut children = document.siblings(Some(cell)).iter();
    children.all(|id| {
        let node = document.node(*id);
        node.is_some_and(|node| node.kind == NodeKind::Paragraph)
    })
}

pub fn can_hold_formula(document: &Document, selection: Selection) -> bool {
    cell_at(document, selection).is_some_and(|(_, cell)| holds_only_text(document, cell.id))
}

pub fn formula_at(document: &Document, selection: Selection) -> Option<&str> {
    let (_, cell) = cell_at(document, selection)?;
    document.node(cell.id)?.formula()
}

pub fn set_formula(document: &Document, selection: Selection, typed: &str) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let formula = stored_formula(typed);
    let cell = cell_at(document, selection).filter(|(_, cell)| holds_only_text(document, cell.id));
    let Some((_, cell)) = cell.filter(|_| formula.is_empty() || is_formula(&formula)) else {
        return builder.finish_keeping_selection();
    };
    if formula.is_empty() {
        builder.set_attribute(cell.id, attribute::FORMULA, None);
        return builder.finish_keeping_selection();
    }
    builder.set_attribute(cell.id, attribute::FORMULA, Some(formula.into()));
    let caret = document.start_of_cell(cell.id).unwrap_or(selection.caret);
    builder.finish(UndoGrouping::Separate, caret)
}

pub fn sum_cells(document: &Document, selection: Selection) -> Transaction {
    let has_a_number_above = cell_at(document, selection).is_some_and(|(table, cell)| {
        let mut above = (table.header_row_count()..cell.place.row).rev();
        above.any(|row| {
            let column = cell.place.column;
            let owner = table.owner(CellPlace { row, column });
            owner.is_some_and(|cell| {
                matches!(document.content_of_cell(cell.id), CellContent::Number(_))
            })
        })
    });
    let formula = if has_a_number_above {
        SUM_ABOVE
    } else {
        SUM_LEFT
    };
    set_formula(document, selection, formula)
}
