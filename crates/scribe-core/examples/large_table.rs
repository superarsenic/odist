#![forbid(unsafe_code)]

use scribe_core::edit::{self, BorderEdges, Side, SortOrder};
use scribe_core::style::{BorderLine, TableStyles};
use scribe_core::{
    CellSide, Document, DocumentParts, History, Id, Node, NodeKind, Position, Selection,
    TableExtent, Text, Transaction, attribute,
};
use std::error::Error;
use std::hint::black_box;
use std::time::{Duration, Instant};

const ROWS: usize = 2_000;
const COLUMNS: usize = 10;
const ROUNDS: usize = 21;

type Edit<'a> = &'a dyn Fn(&Document) -> Transaction;

fn main() -> Result<(), Box<dyn Error>> {
    let document = document_with_a_table()?;
    println!("a table of {ROWS} rows and {COLUMNS} columns, median:");
    measure("reading its grid", || {
        let fresh = document_with_a_table()?;
        let table = *fresh.roots().first().ok_or("no table")?;
        let start = Instant::now();
        let table = fresh.table(table).ok_or("no table")?;
        let time = start.elapsed();
        assert_eq!(table.cells().len(), ROWS * COLUMNS);
        Ok(time)
    })?;
    let root = *document.roots().first().ok_or("no table")?;
    let table = document.table(root).ok_or("no table")?;
    let styles = TableStyles::default();
    measure("preparing its look", || {
        let start = Instant::now();
        black_box(document.table_look(&table, &styles));
        Ok(start.elapsed())
    })?;
    measure("the whole look of every cell", || {
        let start = Instant::now();
        let look = document.table_look(&table, &styles);
        for cell in table.cells() {
            black_box((
                look.padding_of(cell.id),
                look.shading_of(cell),
                look.emphasis_at(cell.place),
                CellSide::ALL.map(|side| look.border_at(cell.place, side)),
            ));
        }
        Ok(start.elapsed())
    })?;
    let caret = Selection::at(place(&document, ROWS / 2, 3)?);
    let rows = |first, last| -> Result<Selection, Box<dyn Error>> {
        Ok(Selection {
            anchor: place(&document, first, 0)?,
            caret: place(&document, last, COLUMNS - 1)?,
        })
    };
    let row = edit::copy_table_part(&document, caret, TableExtent::Row);
    let column = edit::copy_table_part(&document, caret, TableExtent::Column);
    let hundred = edit::copy_fragment(&document, rows(0, 99)?);
    let most = rows(1, ROWS - 1)?;
    let edits: [(&str, Edit); 17] = [
        ("a letter", &|document| {
            edit::insert_text(document, caret, "x")
        }),
        ("a new row", &|document| {
            edit::insert_table_row(document, caret, Side::After)
        }),
        ("a new column", &|document| {
            edit::insert_table_column(document, caret, Side::After)
        }),
        ("deleting a row", &|document| {
            edit::delete_table_rows(document, caret)
        }),
        ("deleting a column", &|document| {
            edit::delete_table_columns(document, caret)
        }),
        ("deleting all rows but one", &|document| {
            edit::delete_table_rows(document, most)
        }),
        ("inserting a copied row", &|document| {
            edit::insert_table_part(document, caret, &row, TableExtent::Row, Side::After)
        }),
        ("inserting a copied column", &|document| {
            edit::insert_table_part(document, caret, &column, TableExtent::Column, Side::After)
        }),
        ("pasting 100 rows over others", &|document| {
            edit::paste_fragment(document, caret, &hundred)
        }),
        ("borders around every cell", &|document| {
            edit::set_borders(document, most, BorderEdges::ALL, Some(BorderLine::NONE))
        }),
        ("a table style", &|document| {
            edit::apply_table_style(document, caret, "blue-stripes", &styles)
        }),
        ("moving a row", &|document| {
            edit::move_table_rows(document, caret, Side::After)
        }),
        ("moving a column", &|document| {
            edit::move_table_columns(document, caret, Side::After)
        }),
        ("sorting the rows", &|document| {
            edit::sort_table_rows(document, caret, SortOrder::Descending, &str::cmp)
        }),
        ("dividing a cell", &|document| {
            edit::divide_cell(document, caret, 2, 2)
        }),
        ("splitting the table", &|document| {
            edit::split_table(document, caret)
        }),
        ("the table as text", &|document| {
            edit::table_to_text(document, caret)
        }),
    ];
    for (name, edit) in edits {
        measure(name, || {
            let mut history = History::new(document.clone(), Id::generate(), Id::generate());
            let start = Instant::now();
            history.commit(edit(history.document()))?;
            Ok(start.elapsed())
        })?;
    }
    measure_formulas()
}

fn measure_formulas() -> Result<(), Box<dyn Error>> {
    let last = COLUMNS - 1;
    let one_sum = document_with(&|row, column| match (row, column) {
        (row, 0) if row == ROWS - 1 => Content::Formula("SUM(ABOVE)"),
        _ => Content::Number,
    })?;
    let totals = document_with(&|row, column| match (row, column) {
        (row, _) if row == ROWS - 1 => Content::Formula("SUM(ABOVE)"),
        (_, column) if column == last => Content::Formula("SUM(LEFT)"),
        _ => Content::Number,
    })?;
    let running = document_with(&|_, column| match column {
        0 => Content::Formula("SUM(ABOVE)+B1"),
        _ => Content::Number,
    })?;
    let cases = [
        ("a digit beside one sum", &one_sum, 5),
        ("a digit under one sum", &one_sum, 0),
        ("a digit among totals of all rows and columns", &totals, 5),
        ("a digit under 2,000 sums of sums", &running, 1),
    ];
    for (name, document, column) in cases {
        let caret = Selection::at(place(document, 0, column)?);
        let mut history = History::new(document.clone(), Id::generate(), Id::generate());
        history.commit(edit::insert_text(history.document(), caret, "1"))?;
        measure(name, || {
            let start = Instant::now();
            history.commit(edit::insert_text(history.document(), caret, "1"))?;
            let time = start.elapsed();
            history.undo(0)?;
            Ok(time)
        })?;
        measure("  and a new row", || {
            let start = Instant::now();
            history.commit(edit::insert_table_row(
                history.document(),
                caret,
                Side::After,
            ))?;
            let time = start.elapsed();
            history.undo(0)?;
            Ok(time)
        })?;
    }
    Ok(())
}

fn measure(
    name: &str,
    mut run: impl FnMut() -> Result<Duration, Box<dyn Error>>,
) -> Result<(), Box<dyn Error>> {
    let mut times = (0..ROUNDS).map(|_| run()).collect::<Result<Vec<_>, _>>()?;
    times.sort_unstable();
    let median = times.get(ROUNDS / 2).ok_or("nothing was measured")?;
    println!("  {name}: {median:.1?}");
    Ok(())
}

fn place(document: &Document, row: usize, column: usize) -> Result<Position, Box<dyn Error>> {
    let block = document.block_at(row * COLUMNS + column);
    Ok(Position::new(block.ok_or("no such cell")?.id, 1))
}

enum Content {
    Word,
    Number,
    Formula(&'static str),
}

fn document_with_a_table() -> Result<Document, Box<dyn Error>> {
    document_with(&|_, _| Content::Word)
}

fn document_with(content: &dyn Fn(usize, usize) -> Content) -> Result<Document, Box<dyn Error>> {
    let table = Node::container(NodeKind::Table);
    let id = table.id;
    let mut nodes = vec![table];
    for row_index in 0..ROWS {
        let row = Node::container(NodeKind::Row).inside(Some(id));
        let row_id = row.id;
        nodes.push(row);
        for column in 0..COLUMNS {
            let mut cell = Node::container(NodeKind::Cell).inside(Some(row_id));
            let text = match content(row_index, column) {
                Content::Word => "dragon",
                Content::Number => "2",
                Content::Formula(formula) => {
                    let stored = Some(formula.into());
                    cell.attributes = cell.attributes.with(attribute::FORMULA, stored);
                    "0"
                }
            };
            let cell_id = cell.id;
            nodes.push(cell);
            nodes.push(Node::paragraph(Text::plain(text)).inside(Some(cell_id)));
        }
    }
    nodes.push(Node::paragraph(Text::plain("after")));
    Ok(Document::from_parts(DocumentParts::in_order(
        Id::generate(),
        nodes,
    ))?)
}
