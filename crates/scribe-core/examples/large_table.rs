#![forbid(unsafe_code)]

use scribe_core::edit::{self, Side};
use scribe_core::style::TableStyles;
use scribe_core::{
    CellSide, Document, DocumentParts, History, Id, Node, NodeKind, Position, Selection,
    TableExtent, Text, Transaction,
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
    let edits: [(&str, Edit); 9] = [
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
    ];
    for (name, edit) in edits {
        measure(name, || {
            let mut history = History::new(document.clone(), Id::generate(), Id::generate());
            let start = Instant::now();
            history.commit(edit(history.document()))?;
            Ok(start.elapsed())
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

fn document_with_a_table() -> Result<Document, Box<dyn Error>> {
    let table = Node::container(NodeKind::Table);
    let id = table.id;
    let mut nodes = vec![table];
    for _ in 0..ROWS {
        let row = Node::container(NodeKind::Row).inside(Some(id));
        let row_id = row.id;
        nodes.push(row);
        for _ in 0..COLUMNS {
            let cell = Node::container(NodeKind::Cell).inside(Some(row_id));
            let cell_id = cell.id;
            nodes.push(cell);
            nodes.push(Node::paragraph(Text::plain("dragon")).inside(Some(cell_id)));
        }
    }
    nodes.push(Node::paragraph(Text::plain("after")));
    Ok(Document::from_parts(DocumentParts::in_order(
        Id::generate(),
        nodes,
    ))?)
}
