#![forbid(unsafe_code)]

use scribe_core::edit::{self, Side};
use scribe_core::{
    Document, DocumentParts, History, Id, Node, NodeKind, Position, Selection, TableExtent, Text,
    Transaction, attribute,
};
use std::error::Error;
use std::time::Instant;

#[derive(Clone, Copy, Default)]
struct Crafted {
    row_span: usize,
    column_span: usize,
    formula: Option<&'static str>,
}

type Row = Vec<Crafted>;
type Edit<'a> = &'a dyn Fn(&Document) -> Transaction;

fn main() -> Result<(), Box<dyn Error>> {
    let plain = Crafted::default();
    let largest = Crafted {
        row_span: 1000,
        column_span: 1000,
        formula: None,
    };
    let tall = Crafted {
        row_span: 1000,
        ..plain
    };
    let stair = |row: usize| {
        let mut cells = vec![plain; 1 + row % 2];
        cells.push(Crafted {
            row_span: 2,
            ..plain
        });
        cells
    };
    let reading_all = Crafted {
        formula: Some("SUM(A1:J1000)"),
        ..plain
    };
    let cases: [(&str, Vec<Row>); 6] = [
        (
            "10,000 rows with a cell of the largest span",
            vec![vec![largest]; 10_000],
        ),
        ("a row of 50,000 tall cells over 1,000 rows", {
            let mut rows = vec![vec![tall; 50_000]];
            rows.resize(1000, vec![plain]);
            rows
        }),
        ("one cell over 1,000 rows and columns", {
            let mut rows = vec![vec![largest]];
            rows.resize(1000, vec![plain]);
            rows
        }),
        (
            "a stair of 5,000 merged cells",
            (0..5000).map(stair).collect(),
        ),
        ("a row of 20,000 cells over 20,000 rows of one", {
            let mut rows = vec![vec![plain; 20_000]];
            rows.resize(20_000, vec![plain]);
            rows
        }),
        (
            "10,000 formulas that read all of them",
            vec![vec![reading_all; 10]; 1000],
        ),
    ];
    let chosen: Option<usize> = std::env::args().nth(1).and_then(|text| text.parse().ok());
    for (index, (name, rows)) in cases.iter().enumerate() {
        if chosen.is_some_and(|chosen| chosen != index) {
            continue;
        }
        println!("{name}:");
        let document = document_with(rows)?;
        let root = *document.roots().first().ok_or("no table")?;
        let start = Instant::now();
        let table = document.table(root).ok_or("no table")?;
        println!("  reading the grid: {:.1?}", start.elapsed());
        let places = (table.row_count(), table.column_count());
        println!("  rows and columns: {places:?}");
        let block = |index| document.block_at(index).ok_or("no block");
        let first = Position::new(block(0)?.id, 0);
        let last = Position::new(block(table.cells().len() - 1)?.id, 0);
        let caret = Selection::at(first);
        let whole = Selection {
            anchor: first,
            caret: last,
        };
        let start = Instant::now();
        let area = document.selected_area(&table, whole);
        println!("  selecting all of {area:?}: {:.1?}", start.elapsed());
        let start = Instant::now();
        let copied = edit::copy_table_part(&document, caret, TableExtent::Table);
        println!("  copying the table: {:.1?}", start.elapsed());
        let row = edit::copy_table_part(&document, caret, TableExtent::Row);
        let edits: [(&str, Edit); 6] = [
            ("a letter", &|document| {
                edit::insert_text(document, caret, "1")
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
            ("inserting the first row again", &|document| {
                edit::insert_table_part(document, caret, &row, TableExtent::Row, Side::After)
            }),
            ("pasting the table over itself", &|document| {
                edit::paste_fragment(document, caret, &copied)
            }),
        ];
        for (name, edit) in edits {
            let mut history = History::new(document.clone(), Id::generate(), Id::generate());
            let start = Instant::now();
            history.commit(edit(history.document()))?;
            println!("  {name}: {:.1?}", start.elapsed());
        }
    }
    Ok(())
}

fn document_with(rows: &[Row]) -> Result<Document, Box<dyn Error>> {
    let table = Node::container(NodeKind::Table);
    let id = table.id;
    let mut nodes = vec![table];
    for cells in rows {
        let row = Node::container(NodeKind::Row).inside(Some(id));
        let row_id = row.id;
        nodes.push(row);
        for crafted in cells {
            let cell = Node::container(NodeKind::Cell).inside(Some(row_id));
            let span = |span: usize| (span > 1).then(|| span.into());
            let attributes = cell
                .attributes
                .with(attribute::ROW_SPAN, span(crafted.row_span))
                .with(attribute::COLUMN_SPAN, span(crafted.column_span))
                .with(attribute::FORMULA, crafted.formula.map(Into::into));
            nodes.push(Node::paragraph(Text::plain("2")).inside(Some(cell.id)));
            nodes.push(Node { attributes, ..cell });
        }
    }
    nodes.push(Node::paragraph(Text::plain("after")));
    Ok(Document::from_parts(DocumentParts::in_order(
        Id::generate(),
        nodes,
    ))?)
}
