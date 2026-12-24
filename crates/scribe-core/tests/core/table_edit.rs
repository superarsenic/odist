use crate::page::Page;
use crate::sample::{build, container, paragraph};
use crate::table::{between_paragraphs, first_table, table_of, three_by_three, with_span};
use proptest::prelude::*;
use scribe_core::edit::{self, Side};
use scribe_core::{
    CellPlace, Document, Id, Node, NodeKind, Operation, Selection, Table, TableExtent, Transaction,
    attribute,
};
use serde_json::{Value, json};

fn two_by_two() -> Page {
    between_paragraphs(table_of(&[&["a", "b"], &["c", "d"]]))
}

fn with_a_merged_cell() -> Page {
    let page = between_paragraphs(table_of(&[&["a", "c"], &["f"], &["g", "h", "i"]]));
    let page = with_span(&page, 1, attribute::ROW_SPAN, json!(2));
    with_span(&page, 1, attribute::COLUMN_SPAN, json!(2))
}

pub fn with_attribute(page: &Page, node: Id, name: &str, value: Value) -> Page {
    let operation = Operation::SetAttribute {
        node,
        name: name.into(),
        from: None,
        to: Some(value),
    };
    let changed = page.document.apply(&Transaction::new(vec![operation]));
    changed.unwrap().into()
}

pub fn cell_of(page: &Page, block: usize) -> Id {
    page.block(block).parent.unwrap()
}

pub fn row_of(page: &Page, row: usize) -> Id {
    first_table(&page.document).row_id(row).unwrap()
}

fn is_rectangular(table: &Table) -> bool {
    let mut rows = 0..table.row_count();
    rows.all(|row| {
        (0..table.column_count()).all(|column| table.owner(CellPlace { row, column }).is_some())
    })
}

pub fn assert_rectangular(document: &Document) {
    let mut open: Vec<Id> = document.roots().to_vec();
    while let Some(id) = open.pop() {
        let node = document.node(id).unwrap();
        if let Some(table) = document.table(id) {
            assert!(is_rectangular(&table));
        }
        open.extend(node.children());
    }
}

pub fn size(page: &Page) -> (usize, usize) {
    assert_rectangular(&page.document);
    let table = first_table(&page.document);
    (table.row_count(), table.column_count())
}

fn first_spans(page: &Page) -> (usize, usize) {
    assert_rectangular(&page.document);
    let cell = first_table(&page.document).cells()[0];
    (cell.row_span, cell.column_span)
}

fn having(page: &Page, name: &str) -> Vec<bool> {
    let table = first_table(&page.document);
    (0..table.row_count())
        .map(|row| {
            let row = page.document.node(table.row_id(row).unwrap()).unwrap();
            row.attributes.get(name).is_some()
        })
        .collect()
}

fn shaded(page: &Page) -> usize {
    let table = first_table(&page.document);
    let cells = table.cells().iter();
    cells
        .filter(|cell| {
            let node = page.document.node(cell.id).unwrap();
            node.attributes.get("shading").is_some()
        })
        .count()
}

fn copied_part(page: &Page, block: usize, extent: TableExtent) -> Document {
    let part = edit::copy_table_part(&page.document, page.caret(block, 0), extent);
    assert_eq!(part.validate(), Ok(()));
    part
}

fn inserted(page: &Page, block: usize, part: &Document, extent: TableExtent, side: Side) -> Page {
    let caret = page.caret(block, 0);
    page.after(|document| edit::insert_table_part(document, caret, part, extent, side))
}

fn texts_of(document: &Document) -> Vec<String> {
    let blocks = document.blocks();
    blocks
        .map(|node| node.text().unwrap().as_str().to_owned())
        .collect()
}

#[test]
fn rows_and_columns_are_added_beside_the_caret() {
    let page = two_by_two();
    let caret = page.caret(1, 1);
    let mut below = page.clone();
    let after = below.change(|document| edit::insert_table_row(document, caret, Side::After));
    assert_eq!(
        below.texts(),
        ["before", "a", "b", "", "", "c", "d", "after"]
    );
    assert_eq!(after, below.caret(3, 0));
    let caret = page.caret(2, 0);
    let mut left = page.clone();
    let after = left.change(|document| edit::insert_table_column(document, caret, Side::Before));
    assert_eq!(
        left.texts(),
        ["before", "a", "", "b", "c", "", "d", "after"]
    );
    assert_eq!(after, left.caret(2, 0));
}

#[test]
fn as_many_rows_and_columns_are_added_as_are_selected() {
    let page = three_by_three();
    let rows = page.whole(1, 4);
    let taller = page.after(|document| edit::insert_table_rows(document, rows, Side::After));
    assert_eq!(size(&taller), (5, 3));
    let columns = page.whole(1, 3);
    let wider = page.after(|document| edit::insert_table_columns(document, columns, Side::Before));
    assert_eq!(size(&wider), (3, 6));
}

#[test]
fn rows_and_columns_are_deleted() {
    let page = three_by_three();
    let caret = page.caret(5, 1);
    let mut shorter = page.clone();
    let after = shorter.change(|document| edit::delete_table_rows(document, caret));
    assert_eq!(
        shorter.texts(),
        ["before", "a", "b", "c", "g", "h", "i", "after"]
    );
    assert_eq!(after, shorter.caret(5, 0));
    let mut narrower = page.clone();
    let after = narrower.change(|document| edit::delete_table_columns(document, caret));
    assert_eq!(
        narrower.texts(),
        ["before", "a", "c", "d", "f", "g", "i", "after"]
    );
    assert_eq!(after, narrower.caret(4, 0));
    let two = page.whole(1, 5);
    let rest = page.after(|document| edit::delete_table_rows(document, two));
    assert_eq!(rest.texts(), ["before", "g", "h", "i", "after"]);
    let rest = page.after(|document| edit::delete_table_columns(document, two));
    assert_eq!(rest.texts(), ["before", "c", "f", "i", "after"]);
}

#[test]
fn deleting_every_row_or_column_deletes_the_table() {
    let page = two_by_two();
    let everything = page.whole(1, 4);
    for delete in [edit::delete_table_rows, edit::delete_table_columns] {
        let mut changed = page.clone();
        let after = changed.change(|document| delete(document, everything));
        assert_eq!(changed.texts(), ["before", "after"]);
        assert_eq!(after, changed.caret(1, 0));
    }
    page.assert_unchanged_by(|document| edit::delete_table(document, page.caret(0, 0)));
    page.assert_unchanged_by(|document| edit::delete_table_rows(document, page.caret(5, 0)));
}

#[test]
fn a_deleted_table_leaves_a_paragraph_where_one_is_needed() {
    let page: Page = build(table_of(&[&["a"]])).unwrap().into();
    let alone = page.after(|document| edit::delete_table(document, page.caret(0, 0)));
    assert_eq!(alone.texts(), [""]);
    let callout = container(NodeKind::Callout);
    let mut nodes = table_of(&[&["a"]]);
    nodes[0].parent = Some(callout.id);
    let nodes = [vec![callout], nodes, vec![paragraph("after")]].concat();
    let page: Page = build(nodes).unwrap().into();
    let mut changed = page.clone();
    let after = changed.change(|document| edit::delete_table(document, page.caret(0, 0)));
    assert_eq!(changed.texts(), ["", "after"]);
    assert_eq!(after, changed.caret(0, 0));
}

#[test]
fn rows_and_columns_stretch_and_shrink_merged_cells() {
    let page = with_a_merged_cell();
    assert_eq!(
        page.texts(),
        ["before", "a", "c", "f", "g", "h", "i", "after"]
    );
    assert_eq!(size(&page), (3, 3));
    let (f, h) = (page.caret(3, 0), page.caret(5, 0));
    let taller = page.after(|document| edit::insert_table_row(document, f, Side::Before));
    assert_eq!(first_spans(&taller), (3, 2));
    let shorter = page.after(|document| edit::delete_table_rows(document, f));
    assert_eq!(first_spans(&shorter), (1, 2));
    let wider = page.after(|document| edit::insert_table_column(document, h, Side::Before));
    assert_eq!(first_spans(&wider), (2, 3));
    let narrower = page.after(|document| edit::delete_table_columns(document, h));
    assert_eq!(first_spans(&narrower), (2, 1));
}

#[test]
fn deleting_the_first_row_of_a_merged_cell_keeps_the_cell() {
    let merged = |rows: &[&[&str]], block| {
        let page = between_paragraphs(table_of(rows));
        with_span(&page, block, attribute::ROW_SPAN, json!(2))
    };
    let first = merged(&[&["a", "b", "c"], &["e", "f"], &["g", "h", "i"]], 1);
    let middle = merged(&[&["x", "a", "c"], &["e", "f"], &["g", "h", "i"]], 2);
    let expected = [["a", "e", "f"], ["e", "a", "f"]];
    for (page, moved) in [first, middle].into_iter().zip(expected) {
        assert_eq!(size(&page), (3, 3));
        let caret = page.caret(3, 0);
        let changed = page.after(|document| edit::delete_table_rows(document, caret));
        assert_eq!(size(&changed), (2, 3));
        assert_eq!(changed.texts()[1..4], moved);
    }
}

#[test]
fn a_row_left_without_cells_goes_with_its_column() {
    let page = between_paragraphs(table_of(&[&["a", "b"], &["c"], &["d", "e"]]));
    let page = with_span(&page, 1, attribute::ROW_SPAN, json!(2));
    let caret = page.caret(3, 0);
    let changed = page.after(|document| edit::delete_table_columns(document, caret));
    assert_eq!(changed.texts(), ["before", "a", "d", "after"]);
    assert_eq!(size(&changed), (2, 1));
    assert_eq!(first_spans(&changed), (1, 1));
}

#[test]
fn column_widths_follow_added_and_deleted_columns() {
    let page = three_by_three();
    let table = first_table(&page.document).id();
    let page = with_attribute(
        &page,
        table,
        attribute::COLUMN_WIDTHS,
        json!("2000,3000,1000"),
    );
    let widths = |page: &Page| {
        let table = page.document.node(table).unwrap();
        table.attributes.get(attribute::COLUMN_WIDTHS).cloned()
    };
    let caret = page.caret(1, 0);
    let wider = page.after(|document| edit::insert_table_column(document, caret, Side::After));
    assert_eq!(widths(&wider), Some(json!("1500,1500,2250,750")));
    let caret = page.caret(2, 0);
    let narrower = page.after(|document| edit::delete_table_columns(document, caret));
    assert_eq!(widths(&narrower), Some(json!("4000,2000")));
    let plain = three_by_three();
    let caret = plain.caret(1, 0);
    let wider = plain.after(|document| edit::insert_table_column(document, caret, Side::After));
    let table = wider
        .document
        .node(first_table(&wider.document).id())
        .unwrap();
    assert_eq!(table.attributes.get(attribute::COLUMN_WIDTHS), None);
}

#[test]
fn new_rows_keep_the_settings_of_the_rows_around_them() {
    let page = two_by_two();
    let page = with_attribute(
        &page,
        row_of(&page, 0),
        attribute::ROW_BREAKS,
        json!("true"),
    );
    let page = with_attribute(&page, row_of(&page, 0), attribute::HEADER, json!("true"));
    let caret = page.caret(1, 0);
    let add = |side| page.after(|document| edit::insert_table_row(document, caret, side));
    let below = add(Side::After);
    assert_eq!(having(&below, attribute::ROW_BREAKS), [true, true, false]);
    assert_eq!(having(&below, attribute::HEADER), [true, false, false]);
    let above = add(Side::Before);
    assert_eq!(having(&above, attribute::HEADER), [true, true, false]);
}

#[test]
fn new_cells_look_like_the_cells_beside_them() {
    let page = (4..=6).fold(three_by_three(), |page, block| {
        let page = with_attribute(&page, cell_of(&page, block), "shading", json!("blue"));
        with_attribute(
            &page,
            cell_of(&page, block),
            attribute::FORMULA,
            json!("=1"),
        )
    });
    let row = |block, side| {
        let caret = page.caret(block, 0);
        page.after(|document| edit::insert_table_row(document, caret, side))
    };
    assert_eq!(shaded(&page), 3);
    assert_eq!(shaded(&row(5, Side::After)), 6);
    assert_eq!(shaded(&row(1, Side::Before)), 3);
    let caret = page.caret(5, 0);
    let wider = page.after(|document| edit::insert_table_column(document, caret, Side::After));
    assert_eq!(shaded(&wider), 4);
    let table = first_table(&wider.document);
    let calculated = table.cells().iter().filter(|cell| {
        let node = wider.document.node(cell.id).unwrap();
        node.attributes.get(attribute::FORMULA).is_some()
    });
    assert_eq!(calculated.count(), 3);
}

#[test]
fn copied_rows_and_columns_are_inserted_beside_the_caret() {
    let page = two_by_two();
    let column = copied_part(&page, 1, TableExtent::Column);
    assert_eq!(texts_of(&column), ["a", "c"]);
    let right = inserted(&page, 4, &column, TableExtent::Column, Side::After);
    assert_eq!(
        right.texts(),
        ["before", "a", "b", "a", "c", "d", "c", "after"]
    );
    let left = inserted(&page, 4, &column, TableExtent::Column, Side::Before);
    assert_eq!(
        left.texts(),
        ["before", "a", "a", "b", "c", "c", "d", "after"]
    );
    let row = copied_part(&page, 2, TableExtent::Row);
    let below = inserted(&page, 2, &row, TableExtent::Row, Side::After);
    assert_eq!(
        below.texts(),
        ["before", "a", "b", "a", "b", "c", "d", "after"]
    );
    let tall = copied_part(&three_by_three(), 1, TableExtent::Column);
    let grown = inserted(&page, 1, &tall, TableExtent::Column, Side::After);
    assert_eq!(size(&grown), (3, 3));
    let elsewhere = inserted(&page, 0, &row, TableExtent::Row, Side::After);
    assert_eq!(
        elsewhere.texts(),
        ["", "a", "b", "before", "a", "b", "c", "d", "after"]
    );
}

#[test]
fn an_inserted_row_brings_its_own_height_and_breaks() {
    let page = two_by_two();
    let page = with_attribute(
        &page,
        row_of(&page, 0),
        attribute::ROW_HEIGHT,
        json!("40.0"),
    );
    let page = with_attribute(
        &page,
        row_of(&page, 1),
        attribute::ROW_BREAKS,
        json!("true"),
    );
    let row = copied_part(&page, 1, TableExtent::Row);
    let below = inserted(&page, 3, &row, TableExtent::Row, Side::After);
    assert_eq!(having(&below, attribute::ROW_HEIGHT), [true, false, true]);
    assert_eq!(having(&below, attribute::ROW_BREAKS), [false, true, false]);
}

#[test]
fn one_cell_is_copied_as_a_cell() {
    let page = two_by_two();
    let page = with_attribute(&page, cell_of(&page, 4), "shading", json!("red"));
    let part = copied_part(&page, 4, TableExtent::Cell);
    assert_eq!(texts_of(&part), ["d"]);
    assert!(part.table(part.roots()[0]).is_some());
    let selected = page.whole(1, 3);
    let filled = page.after(|document| edit::paste_fragment(document, selected, &part));
    assert_eq!(filled.texts(), ["before", "d", "b", "d", "d", "after"]);
    assert_eq!(shaded(&filled), 3);
    let whole = copied_part(&page, 4, TableExtent::Table);
    assert_eq!(texts_of(&whole), ["a", "b", "c", "d"]);
}

#[test]
fn a_copied_column_keeps_nested_tables_and_looks() {
    let mut nodes = table_of(&[&["a", "b"], &["c", "d"]]);
    let cell = nodes
        .iter()
        .find(|node| node.text().is_some_and(|text| text.as_str() == "b"));
    let cell = cell.unwrap().parent;
    let mut inner = table_of(&[&["x", "y"]]);
    inner[0].parent = cell;
    nodes.extend(inner);
    let page = between_paragraphs(nodes);
    let page = with_attribute(&page, cell_of(&page, 2), "shading", json!("red"));
    assert_eq!(
        page.texts(),
        ["before", "a", "b", "x", "y", "c", "d", "after"]
    );
    let column = copied_part(&page, 2, TableExtent::Column);
    assert_eq!(texts_of(&column), ["b", "x", "y", "d"]);
    let inner = copied_part(&page, 3, TableExtent::Column);
    assert_eq!(texts_of(&inner), ["x"]);
    let pasted = inserted(&page, 1, &column, TableExtent::Column, Side::Before);
    assert_eq!(size(&pasted), (2, 3));
    assert_eq!(shaded(&pasted), 2);
    let expected = [
        "before", "b", "x", "y", "a", "b", "x", "y", "d", "c", "d", "after",
    ];
    assert_eq!(pasted.texts(), expected);
}

fn pasted(page: &Page, target: Selection, fragment: &Document) -> Page {
    page.after(|document| edit::paste_fragment(document, target, fragment))
}

#[test]
fn cells_pasted_into_a_table_replace_cells_and_make_it_grow() {
    let page = three_by_three();
    let copied = edit::copy_fragment(&page.document, page.whole(1, 5));
    let over = pasted(&page, page.caret(5, 0), &copied);
    let expected = [
        "before", "a", "b", "c", "d", "a", "b", "g", "d", "e", "after",
    ];
    assert_eq!(over.texts(), expected);
    let grown = pasted(&page, page.caret(9, 0), &copied);
    let expected = [
        "before", "a", "b", "c", "", "d", "e", "f", "", "g", "h", "a", "b", "", "", "d", "e",
        "after",
    ];
    assert_eq!(grown.texts(), expected);
    assert_eq!(size(&grown), (4, 4));
}

#[test]
fn a_pasted_cell_replaces_the_formula_of_the_cell_under_it() {
    let page = three_by_three();
    let page = with_attribute(&page, cell_of(&page, 5), attribute::FORMULA, json!("=A1"));
    let formulas = |page: &Page| {
        let table = first_table(&page.document);
        let cells = table.cells().iter();
        cells
            .map(|cell| page.document.node(cell.id).unwrap())
            .filter(|cell| cell.attributes.get(attribute::FORMULA).is_some())
            .count()
    };
    let same_text = build(table_of(&[&["e", "e"]])).unwrap();
    assert_eq!(formulas(&pasted(&page, page.caret(5, 0), &same_text)), 0);
    let calculated = copied_part(&page, 5, TableExtent::Cell);
    let filled = pasted(&page, page.whole(1, 2), &calculated);
    assert_eq!(formulas(&filled), 3);
}

#[test]
fn cells_repeat_to_fill_a_larger_selection() {
    let page = three_by_three();
    let row = edit::copy_fragment(&page.document, page.whole(1, 3));
    let mut filled = page.clone();
    let target = page.whole(4, 9);
    let after = filled.change(|document| edit::paste_fragment(document, target, &row));
    assert_eq!(
        filled.texts(),
        [
            "before", "a", "b", "c", "a", "b", "c", "a", "b", "c", "after"
        ]
    );
    assert_eq!(after, filled.caret(9, 1));
    let two = build(table_of(&[&["x", "y"]])).unwrap();
    assert_eq!(
        pasted(&page, page.whole(1, 5), &two).texts(),
        [
            "before", "x", "y", "c", "x", "y", "f", "g", "h", "i", "after"
        ]
    );
}

#[test]
fn merged_cells_keep_their_shape_when_pasted_into_a_table() {
    let merged = with_a_merged_cell();
    let copied = edit::copy_fragment(&merged.document, merged.whole(1, 6));
    let page = three_by_three();
    let changed = pasted(&page, page.caret(2, 0), &copied);
    assert_eq!(size(&changed), (3, 4));
    let table = first_table(&changed.document);
    let cell = *table.owner(CellPlace { row: 0, column: 1 }).unwrap();
    assert_eq!((cell.row_span, cell.column_span), (2, 2));
    let g = table.owner(CellPlace { row: 2, column: 1 }).unwrap();
    let g = changed.document.first_block_within(g.id).unwrap();
    assert_eq!(g.text().unwrap().as_str(), "g");
}

#[test]
fn cells_pasted_over_merged_cells_split_them() {
    let merged = with_a_merged_cell();
    let cells = build(table_of(&[&["1", "2"], &["3", "4"]])).unwrap();
    let last = pasted(&merged, merged.caret(3, 0), &cells);
    assert_eq!(size(&last), (3, 4));
    assert_eq!(first_spans(&last), (2, 2));
    let row = build(table_of(&[&["1", "2", "3"]])).unwrap();
    let split = pasted(&merged, merged.caret(1, 0), &row);
    assert_eq!(first_spans(&split), (1, 1));
    assert_eq!(
        split.texts(),
        ["before", "1", "2", "3", "", "", "f", "g", "h", "i", "after"]
    );
}

#[test]
fn each_part_of_a_split_cell_keeps_its_own_look() {
    let rows: [&[&str]; 3] = [&["p", "q", "r", "tall", "s"], &["wide", "t"], &["u"]];
    let page = between_paragraphs(table_of(&rows));
    let page = with_span(&page, 4, attribute::ROW_SPAN, json!(3));
    let page = with_span(&page, 6, attribute::ROW_SPAN, json!(2));
    let page = with_span(&page, 6, attribute::COLUMN_SPAN, json!(3));
    let page = with_attribute(&page, cell_of(&page, 4), "shading", json!("blue"));
    assert_eq!(size(&page), (3, 5));
    let cells = build(table_of(&[&["1"; 5], &["2"; 5]])).unwrap();
    let changed = pasted(&page, page.caret(6, 0), &cells);
    assert_eq!(size(&changed), (3, 5));
    let table = first_table(&changed.document);
    for cell in table.cells() {
        let node = changed.document.node(cell.id).unwrap();
        let is_shaded = node.attributes.get("shading").is_some();
        assert_eq!(is_shaded, cell.place.column == 3);
    }
}

#[test]
fn missing_cells_of_a_file_are_added_where_cells_are_pasted() {
    let page = between_paragraphs(table_of(&[&["a", "b", "c"], &["d"], &["e", "f", "g"]]));
    let fragment = build(table_of(&[&["1"], &["2"]])).unwrap();
    let changed = pasted(&page, page.caret(3, 0), &fragment);
    assert_eq!(size(&changed), (3, 3));
    assert_eq!(
        changed.texts(),
        [
            "before", "a", "b", "1", "d", "", "2", "e", "f", "g", "after"
        ]
    );
}

fn page_with_many_tables() -> Page {
    let mut nodes = vec![paragraph("before")];
    let table = table_of(&[&["a", "c"], &["f"], &["g", "h", "i"]]);
    let holder = table.last().map(|node| node.id);
    let mut inner = table_of(&[&["x", "y"], &["z", "w"]]);
    inner[0].parent = holder;
    nodes.extend(table);
    nodes.extend(inner);
    nodes.extend(table_of(&[&["1", "2"]]));
    nodes.push(paragraph("after"));
    let page: Page = build(nodes).unwrap().into();
    let page = with_span(&page, 1, attribute::ROW_SPAN, json!(2));
    with_span(&page, 1, attribute::COLUMN_SPAN, json!(2))
}

fn arbitrary_table_edit(document: &Document, choice: [u32; 6]) -> Transaction {
    let blocks: Vec<&Node> = document.blocks().map(|node| &**node).collect();
    let place = |index: u32| {
        let node = blocks[index as usize % blocks.len()];
        scribe_core::Position::new(node.id, 0)
    };
    let caret = Selection::at(place(choice[1]));
    let range = Selection {
        anchor: place(choice[1]),
        caret: place(choice[2]),
    };
    let copied = Selection {
        anchor: place(choice[3]),
        caret: place(choice[4]),
    };
    let side = if choice[5].is_multiple_of(2) {
        Side::Before
    } else {
        Side::After
    };
    let extent = if choice[5] % 4 < 2 {
        TableExtent::Row
    } else {
        TableExtent::Column
    };
    let is_large = blocks.len() > 120;
    match choice[0] % 12 {
        0 => edit::insert_table_rows(document, range, side),
        1 => edit::insert_table_columns(document, range, side),
        2 | 3 => edit::delete_table_rows(document, range),
        4 | 5 => edit::delete_table_columns(document, range),
        6 => edit::delete_table(document, caret),
        _ if is_large => edit::delete_table_rows(document, caret),
        7 | 8 => {
            let part = edit::copy_table_part(document, copied, extent);
            assert_eq!(part.validate(), Ok(()));
            edit::insert_table_part(document, caret, &part, extent, side)
        }
        9 => edit::paste_nested(document, caret, &edit::copy_fragment(document, copied)),
        _ => edit::paste_fragment(document, range, &edit::copy_fragment(document, copied)),
    }
}

proptest! {
    #[test]
    fn edited_tables_stay_rectangular(
        choices in proptest::collection::vec(any::<[u32; 6]>(), 1..25),
    ) {
        let mut page = page_with_many_tables();
        assert_rectangular(&page.document);
        for choice in choices {
            page.change(|document| arbitrary_table_edit(document, choice));
            assert_rectangular(&page.document);
        }
    }
}
