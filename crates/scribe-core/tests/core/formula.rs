use crate::page::Page;
use crate::sample::{build, marked, paragraph};
use crate::table::{between_paragraphs, first_table, table_of};
use crate::table_edit::{row_of, with_attribute};
use proptest::prelude::*;
use scribe_core::edit::{self, Side};
use scribe_core::{
    CellPlace, Document, History, Id, Look, Marks, NodeKind, Operation, Position, Selection,
    TableExtent, Transaction, attribute,
};
use serde_json::json;

const NUMBERS: [&[&str]; 3] = [&["1", "2", "3"], &["4", "5", "6"], &["", "", ""]];

fn page_of(rows: &[&[&str]]) -> Page {
    between_paragraphs(table_of(rows))
}

fn cell(page: &Page, name: &str) -> Id {
    let table = first_table(&page.document);
    let cells = table.cells().iter();
    let mut named = cells.filter(|cell| cell.place.name() == name);
    named.next().unwrap().id
}

fn start(page: &Page, name: &str) -> Selection {
    Selection::at(page.document.start_of_cell(cell(page, name)).unwrap())
}

fn text<'a>(page: &'a Page, name: &str) -> &'a str {
    let block = page.document.first_block_within(cell(page, name)).unwrap();
    block.text().unwrap().as_str()
}

fn formula<'a>(page: &'a Page, name: &str) -> Option<&'a str> {
    edit::formula_at(&page.document, start(page, name))
}

fn with_formula(page: &Page, name: &str, typed: &str) -> Page {
    let at = start(page, name);
    page.after(|document| edit::set_formula(document, at, typed))
}

fn typed(page: &Page, name: &str, offset: u32, added: &str) -> Page {
    let mut at = start(page, name);
    at.caret.offset.0 = offset;
    at.anchor = at.caret;
    page.after(|document| edit::insert_text(document, at, added))
}

fn calculated(rows: &[&[&str]], name: &str, typed: &str) -> String {
    let page = with_formula(&page_of(rows), name, typed);
    text(&page, name).to_owned()
}

pub fn assert_calculated(document: &Document) {
    let mut open: Vec<Id> = document.roots().to_vec();
    while let Some(id) = open.pop() {
        open.extend(document.node(id).unwrap().children());
        let Some(table) = document.table(id) else {
            continue;
        };
        for (cell, result) in document.formula_results(&table) {
            let shown: Vec<&str> = document
                .blocks_within(cell)
                .map(|node| node.text().unwrap().as_str())
                .collect();
            assert_eq!(shown, [result]);
        }
    }
}

#[test]
fn formulas_follow_the_usual_order_of_arithmetic() {
    let expected = [
        ("1+2*3", "7"),
        ("=(1+2)*3", "9"),
        ("-2^2", "-4"),
        ("2--3", "5"),
        ("200*15%", "30"),
        ("0.1+0.2", "0.3"),
        ("1/3", "0.3333333333"),
        ("0*-1", "0"),
        ("2^-1", "0.5"),
        ("10-4-3", "3"),
        ("100/10/5", "2"),
        ("10^15", "1e+15"),
        ("-123456789*10^10", "-1.23457e+18"),
    ];
    for (typed, result) in expected {
        assert_eq!(calculated(&NUMBERS, "C3", typed), result, "{typed}");
    }
}

#[test]
fn formulas_read_cells_ranges_and_directions() {
    let expected = [
        ("a1+B2", "6"),
        ("sum(a1:b2)", "12"),
        ("SUM(B2:A1; 10)", "22"),
        ("SUM(ABOVE)", "9"),
        ("AVERAGE(A1:C2)", "3.5"),
        ("MIN(A1:C2)+MAX(A1:C2)", "7"),
        ("COUNT(A1:C3)", "#CYCLE!"),
        ("COUNT(A1:B3)", "4"),
        ("PRODUCT(A1:C2)", "720"),
        ("ROUND(10/4; 2)", "2.50"),
        ("ROUND(1250; -2)", "1300"),
        ("-ROUND(2.5)", "-3"),
        ("ABS(A1-C2)", "5"),
    ];
    for (typed, result) in expected {
        assert_eq!(calculated(&NUMBERS, "C3", typed), result, "{typed}");
    }
    assert_eq!(calculated(&[&["", "2", "3"]], "A1", "SUM(RIGHT)"), "5");
    assert_eq!(calculated(&[&["2", ""]], "B1", "SUM(LEFT)"), "2");
    assert_eq!(
        calculated(&[&[""], &["2"], &["7"]], "A1", "SUM(BELOW)"),
        "9"
    );
}

#[test]
fn words_are_skipped_by_functions_and_refused_by_arithmetic() {
    let prices: [&[&str]; 4] = [&["Price"], &["$1,200.50"], &["99.5 €"], &[""]];
    assert_eq!(calculated(&prices, "A4", "SUM(ABOVE)"), "1300");
    assert_eq!(calculated(&prices, "A4", "A1+1"), "#VALUE!");
}

#[test]
fn a_header_row_stays_out_of_sums_over_the_cells_above() {
    let page = page_of(&[&["2025"], &["4"], &[""]]);
    let headed = with_attribute(&page, row_of(&page, 0), attribute::HEADER, json!("true"));
    let summed = with_formula(&headed, "A3", "SUM(ABOVE)");
    assert_eq!(text(&summed, "A3"), "4");
    let row = row_of(&page, 0);
    let without = summed.after(|_| Transaction {
        selection_after: Some(start(&page, "A1")),
        ..Transaction::new(vec![Operation::SetAttribute {
            node: row,
            name: attribute::HEADER.into(),
            from: Some(json!("true")),
            to: None,
        }])
    });
    assert_eq!(text(&without, "A3"), "2029");
}

#[test]
fn results_use_the_decimal_mark_of_the_table() {
    let page = page_of(&[&["1,5", ""], &["2,25", ""], &["", ""]]);
    let page = with_formula(&page, "A3", "SUM(ABOVE)");
    let page = with_formula(&page, "B3", "1/2");
    assert_eq!((text(&page, "A3"), text(&page, "B3")), ("3,75", "0,5"));
    let mixed = typed(&page, "B1", 0, "0.5");
    assert_eq!((text(&mixed, "A3"), text(&mixed, "B3")), ("3.75", "0.5"));
}

#[test]
fn formulas_that_cannot_be_worked_out_say_why() {
    let expected = [
        ("Z9", "#REF!"),
        ("SUM(A1:Z9)", "#REF!"),
        ("1/0", "#DIV/0!"),
        ("AVERAGE(A3)", "#DIV/0!"),
        ("C3+1", "#CYCLE!"),
        ("10^999", "#VALUE!"),
        ("ROUND(A1:B2, 2)", "#VALUE!"),
    ];
    for (typed, result) in expected {
        assert_eq!(calculated(&NUMBERS, "C3", typed), result, "{typed}");
    }
    let page = page_of(&NUMBERS);
    let at = start(&page, "C3");
    page.assert_unchanged_by(|document| edit::set_formula(document, at, "1+"));
    page.assert_unchanged_by(|document| edit::set_formula(document, page.caret(0, 0), "1"));
}

#[test]
fn an_unreadable_formula_from_a_file_shows_an_error() {
    let page = page_of(&NUMBERS);
    let page = with_attribute(
        &page,
        cell(&page, "C3"),
        attribute::FORMULA,
        json!("SUM(C1"),
    );
    let table = first_table(&page.document);
    let results = page.document.formula_results(&table);
    assert_eq!(results, [(cell(&page, "C3"), "#ERROR!".to_owned())]);
}

#[test]
fn every_formula_in_a_circle_and_all_that_read_it_say_so() {
    let page = page_of(&[&["", "", "", "5"]]);
    let page = with_formula(&page, "A1", "B1+1");
    let page = with_formula(&page, "B1", "D1+1");
    let page = with_formula(&page, "C1", "A1");
    assert_eq!(text(&page, "C1"), "7");
    let circle = with_formula(&page, "B1", "A1+1");
    let shown = ["A1", "B1", "C1"].map(|name| text(&circle, name));
    assert_eq!(shown, ["#CYCLE!"; 3]);
    let broken = with_formula(&circle, "B1", "D1");
    let shown = ["A1", "B1", "C1"].map(|name| text(&broken, name));
    assert_eq!(shown, ["6", "5", "6"]);
}

#[test]
fn a_longer_circle_reaches_every_formula_in_it() {
    let page = with_formula(&page_of(&[&["", "", "", "5"]]), "A1", "B1");
    let page = with_formula(&page, "B1", "C1");
    let page = with_formula(&page, "C1", "D1");
    for closing in ["A1", "B1", "C1"] {
        for last in ["A1", "B1"] {
            let circle = with_formula(&with_formula(&page, "C1", closing), "D1", last);
            assert_calculated(&circle.document);
        }
    }
}

#[test]
fn a_long_chain_of_formulas_is_worked_out() {
    let rows: Vec<&[&str]> = vec![&["1"]; 300];
    let mut nodes = table_of(&rows);
    let cells = nodes.iter_mut().filter(|node| node.kind == NodeKind::Cell);
    for (row, cell) in cells.enumerate().take(299) {
        let formula = json!(format!("A{}+1", row + 2));
        cell.attributes = cell.attributes.with(attribute::FORMULA, Some(formula));
    }
    let page = typed(&between_paragraphs(nodes), "A300", 1, "0");
    assert_eq!(text(&page, "A1"), "309");
}

#[test]
fn results_change_with_the_cells_they_read_in_one_step() {
    let page = with_formula(&page_of(&NUMBERS), "C3", "SUM(ABOVE)");
    let page = with_formula(&page, "B3", "C3*2");
    assert_eq!(text(&page, "B3"), "18");
    let mut history = History::new(page.document.clone(), Id::generate(), Id::generate());
    let letter = edit::insert_text(&page.document, start(&page, "C1"), "1");
    history.commit(letter).unwrap();
    let changed = Page::from(history.document().clone());
    assert_eq!((text(&changed, "C3"), text(&changed, "B3")), ("19", "38"));
    history.undo(0).unwrap();
    assert_eq!(history.document(), &page.document);
}

#[test]
fn only_formulas_that_depend_on_a_change_are_written() {
    let page = with_formula(&page_of(&NUMBERS), "A3", "SUM(ABOVE)");
    let page = with_formula(&page, "B3", "SUM(ABOVE)");
    let operations = |at: Selection, text: &str| {
        let letter = edit::insert_text(&page.document, at, text);
        edit::settled(&page.document, letter).operations.len()
    };
    assert_eq!(operations(start(&page, "C1"), "1"), 1);
    assert_eq!(operations(page.caret(0, 1), "1"), 1);
    assert_eq!(operations(start(&page, "B1"), "1"), 3);
}

#[test]
fn a_result_that_reads_an_unchanged_formula_keeps_its_precision() {
    let page = page_of(&[&["1", "3", "", "", "1"]]);
    let page = with_formula(&page, "C1", "A1/B1");
    let page = with_formula(&page, "D1", "C1*3*E1");
    assert_eq!(text(&page, "D1"), "1");
    let page = typed(&page, "E1", 1, "0");
    assert_eq!(text(&page, "D1"), "10");
}

#[test]
fn typing_over_a_result_removes_the_formula() {
    let page = with_formula(&page_of(&NUMBERS), "C3", "SUM(ABOVE)");
    let page = with_formula(&page, "B3", "C3+1");
    let page = typed(&page, "C3", 1, "0");
    assert_eq!((text(&page, "C3"), formula(&page, "C3")), ("90", None));
    assert_eq!(text(&page, "B3"), "91");
    let split = with_formula(&page, "C3", "SUM(ABOVE)");
    let at = start(&split, "C3");
    let split =
        split.after(|document| edit::break_paragraph(document, at, &edit::is_followed_by_body));
    assert_eq!(formula(&split, "C3"), None);
}

#[test]
fn formatting_a_result_keeps_the_formula_and_its_look_stays() {
    let page = with_formula(&page_of(&NUMBERS), "C3", "SUM(ABOVE)");
    let block = page.document.first_block_within(cell(&page, "C3")).unwrap();
    let whole = Selection {
        anchor: Position::new(block.id, 0),
        caret: Position::new(block.id, 1),
    };
    let page = page.after(|document| edit::toggle_look(document, whole, Look::BOLD));
    let page = typed(&page, "C1", 0, "1");
    assert_eq!(
        (text(&page, "C3"), formula(&page, "C3")),
        ("19", Some("SUM(ABOVE)"))
    );
    let block = page.document.first_block_within(cell(&page, "C3")).unwrap();
    let bold = marked("19", Marks::of(Look::BOLD));
    assert_eq!(block.text(), bold.text());
}

#[test]
fn removing_a_formula_keeps_its_result() {
    let page = with_formula(&page_of(&NUMBERS), "C3", "SUM(ABOVE)");
    let page = with_formula(&page, "C3", "");
    assert_eq!((text(&page, "C3"), formula(&page, "C3")), ("9", None));
}

#[test]
fn references_follow_cells_that_move() {
    let page = with_formula(&page_of(&NUMBERS), "C3", "SUM(A1:B2)+A2+Z99");
    let first = start(&page, "A1");
    let taller = page.after(|document| edit::insert_table_row(document, first, Side::After));
    assert_eq!(formula(&taller, "C4"), Some("SUM(A1:B3)+A3+Z99"));
    let wider = page.after(|document| edit::insert_table_column(document, first, Side::Before));
    assert_eq!(formula(&wider, "D3"), Some("SUM(B1:C2)+B2+Z99"));
    let second = start(&page, "A2");
    let shorter = page.after(|document| edit::delete_table_rows(document, second));
    assert_eq!(formula(&shorter, "C2"), Some("SUM(A1:B1)+#REF!+Z99"));
    assert_eq!(text(&shorter, "C2"), "#REF!");
}

#[test]
fn new_rows_do_not_copy_formulas() {
    let page = with_formula(&page_of(&NUMBERS), "C3", "SUM(ABOVE)");
    let last = start(&page, "C3");
    let added = page.after(|document| edit::insert_table_row(document, last, Side::After));
    assert_eq!(formula(&added, "C4"), None);
    assert_eq!(formula(&added, "C3"), Some("SUM(ABOVE)"));
}

#[test]
fn the_quick_sum_adds_the_numbers_above_or_else_to_the_left() {
    let summed = |rows: &[&[&str]]| {
        let page = page_of(rows);
        let at = start(&page, "B2");
        let page = page.after(|document| edit::sum_cells(document, at));
        (
            formula(&page, "B2").unwrap().to_owned(),
            text(&page, "B2").to_owned(),
        )
    };
    let above = summed(&[&["Item", "3"], &["5", ""]]);
    assert_eq!(above, ("SUM(ABOVE)".to_owned(), "3".to_owned()));
    let left = summed(&[&["Item", "Total"], &["5", ""]]);
    assert_eq!(left, ("SUM(LEFT)".to_owned(), "5".to_owned()));
}

fn pasted(page: &Page, target: Selection, fragment: &Document) -> Page {
    page.after(|document| edit::paste_fragment(document, target, fragment))
}

#[test]
fn a_pasted_formula_is_worked_out_where_it_arrives() {
    let page = with_formula(&page_of(&NUMBERS), "C3", "SUM(ABOVE)");
    let copied = edit::copy_table_part(&page.document, start(&page, "C3"), TableExtent::Cell);
    let cells = |page: &Page| Selection {
        anchor: start(page, "A3").caret,
        caret: start(page, "B3").caret,
    };
    let filled = pasted(&page, cells(&page), &copied);
    let shown = ["A3", "B3", "C3"].map(|name| (text(&filled, name), formula(&filled, name)));
    let sum = Some("SUM(ABOVE)");
    assert_eq!(shown, [("5", sum), ("7", sum), ("9", sum)]);
    let again = pasted(&filled, cells(&filled), &copied);
    assert_eq!(text(&again, "B3"), "7");
    assert_eq!(formula(&again, "B3"), sum);
    let alone = pasted(&page, page.caret(0, 0), &copied);
    assert_eq!(text(&alone, "A1"), "0");
}

#[test]
fn a_cell_pasted_over_a_formula_replaces_it() {
    let page = with_formula(&page_of(&NUMBERS), "C3", "SUM(ABOVE)");
    for (new, shown) in [("9", "9"), ("12", "12")] {
        let plain = build(table_of(&[&[new, new]])).unwrap();
        let changed = pasted(&page, start(&page, "B3"), &plain);
        assert_eq!(
            (text(&changed, "C3"), formula(&changed, "C3")),
            (shown, None)
        );
    }
    let block = page.document.first_block_within(cell(&page, "C3")).unwrap();
    let result = Selection {
        anchor: Position::new(block.id, 0),
        caret: Position::new(block.id, 1),
    };
    let copied = edit::copy_fragment(&page.document, result);
    let changed = pasted(&page, result, &copied);
    assert_eq!((text(&changed, "C3"), formula(&changed, "C3")), ("9", None));
    let word = Page::of(&["words"]);
    let copied = edit::copy_fragment(&word.document, word.whole(0, 0));
    let changed = pasted(&page, start(&page, "C3"), &copied);
    assert_eq!(
        (text(&changed, "C3"), formula(&changed, "C3")),
        ("words9", None)
    );
}

#[test]
fn a_table_inside_a_cell_is_worked_out_before_the_table_around_it() {
    let mut nodes = table_of(&[&["", "x"]]);
    let holder = nodes.iter().find(|node| node.kind == NodeKind::Cell);
    let holder = holder.unwrap().id;
    let mut inner = table_of(&[&["2", ""]]);
    inner[0].parent = Some(holder);
    let inner_table = inner[0].id;
    nodes.extend(inner);
    let page = with_formula(&between_paragraphs(nodes), "B1", "A1");
    let table = page.document.table(inner_table).unwrap();
    let at = |index: usize| {
        let cell = table.cells()[index].id;
        Selection::at(page.document.start_of_cell(cell).unwrap())
    };
    let page = page.after(|document| edit::set_formula(document, at(1), "A1*2"));
    let page = page.after(|document| edit::insert_text(document, at(0), "1"));
    assert_calculated(&page.document);
    assert_eq!(page.texts(), ["before", "", "12", "24", "#VALUE!", "after"]);
}

#[test]
fn a_note_marked_in_a_result_leaves_with_it() {
    let page = page_of(&NUMBERS);
    let at = start(&page, "C3");
    let page = page.after(|document| edit::insert_footnote(document, at, &Marks::default()));
    assert!(page.document.notes().is_some());
    let page = with_formula(&page, "C3", "SUM(ABOVE)");
    assert_eq!(text(&page, "C3"), "9");
    assert!(page.document.notes().is_none());
}

proptest! {
    #[test]
    fn formulas_stay_worked_out_whatever_is_edited(
        choices in proptest::collection::vec(any::<[u32; 4]>(), 1..40),
    ) {
        let mut page = page_of(&NUMBERS);
        for [kind, block, detail, other] in choices {
            let blocks = page.document.block_count();
            let caret = page.caret(block as usize % blocks, 0);
            let range = page.between((block as usize % blocks, 0), (other as usize % blocks, 0));
            let side = if detail % 2 == 0 { Side::Before } else { Side::After };
            page.change(|document| match kind % 12 {
                0 => edit::insert_table_row(document, caret, side),
                1 => edit::insert_table_column(document, caret, side),
                2 => edit::delete_table_rows(document, caret),
                3 => edit::delete_table_columns(document, caret),
                4 => edit::set_formula(document, caret, "SUM(A1:B2)*2"),
                5 => edit::sum_cells(document, caret),
                6 => edit::set_formula(document, caret, "A2+C1/3"),
                7 => edit::set_formula(document, caret, "SUM(BELOW)+ROUND(B1, 1)"),
                8 if blocks < 150 => {
                    edit::paste_fragment(document, caret, &edit::copy_fragment(document, range))
                }
                9 => edit::insert_text(document, caret, "0,5"),
                10 => edit::delete_selection(document, range),
                _ => edit::insert_text(document, caret, "7"),
            });
            assert_calculated(&page.document);
        }
    }
}

#[test]
fn places_have_the_names_formulas_use() {
    assert_eq!(CellPlace { row: 2, column: 27 }.name(), "AB3");
}

#[test]
fn a_result_inside_a_cell_can_change_the_decimal_mark_around_it() {
    let mut nodes = table_of(&[&["", ""]]);
    let holder = nodes.iter().find(|node| node.kind == NodeKind::Cell);
    let holder = holder.unwrap().id;
    let mut inner = table_of(&[&["1,5"]]);
    inner[0].parent = Some(holder);
    nodes.extend(inner);
    let page = with_formula(&between_paragraphs(nodes), "B1", "1/2");
    assert_eq!(page.texts()[2..4], ["1,5", "0,5"]);
    let caret = page.caret(2, 0);
    let page = page.after(|document| edit::set_formula(document, caret, "1/2"));
    assert_eq!(page.texts()[2..4], ["0.5", "0.5"]);
}

#[test]
fn results_are_rounded_to_the_digits_a_number_can_hold() {
    let expected = [
        ("19.99*100000", "1999000"),
        ("0.1+0.2-0.3", "0"),
        ("1.1*1.1*100", "121"),
        ("4.35*100", "435"),
        ("123456789012345*1", "123456789012345"),
        ("999999999999999+0.9", "1e+15"),
        ("ROUND(19.99*100000; 2)", "1999000.00"),
        ("ROUND(1.005; 2)", "1.01"),
        ("ROUND(2.675; 2)", "2.68"),
        ("ROUND(1234567890123.456; 2)", "1234567890123.46"),
    ];
    for (typed, result) in expected {
        assert_eq!(calculated(&NUMBERS, "C3", typed), result, "{typed}");
    }
}

#[test]
fn other_cells_decide_how_a_group_of_three_digits_is_read() {
    let doubled = |first: &str, other: &str| {
        let page = page_of(&[&[first, other, ""]]);
        text(&with_formula(&page, "C1", "A1*2"), "C1").to_owned()
    };
    let expected = [
        ("1,234", "", "2468"),
        ("1,234", "7", "2468"),
        ("1,234", "1.5", "2468"),
        ("1,234", "0,5", "2,468"),
        ("1,234", "1.234.567", "2,468"),
        ("1.234", "", "2.468"),
        ("1.234", "1,234,567", "2.468"),
        ("1.234", "0,5", "2468"),
        ("1.234", "1,234", "2.468"),
        ("0,125", "", "0,25"),
    ];
    for (first, other, result) in expected {
        assert_eq!(doubled(first, other), result, "{first} beside {other}");
    }
    let page = with_formula(&page_of(&[&["1,234", "", ""]]), "C1", "A1*2");
    let page = typed(&page, "B1", 0, "0,5");
    assert_eq!(text(&page, "C1"), "2,468");
}

#[test]
fn several_paragraphs_in_a_cell_are_words() {
    let mut nodes = table_of(&[&["12", "5", ""]]);
    let holder = nodes.iter().find(|node| node.kind == NodeKind::Cell);
    let holder = holder.unwrap().id;
    nodes.push(paragraph("24").inside(holder));
    let page = between_paragraphs(nodes);
    let sum = with_formula(&page, "C1", "SUM(LEFT)");
    assert_eq!(text(&sum, "C1"), "5");
    let direct = with_formula(&page, "C1", "A1+1");
    assert_eq!(text(&direct, "C1"), "#VALUE!");
    let cleared = direct.after(|document| {
        let second = Selection {
            anchor: direct.at(2, 0),
            caret: direct.at(2, 2),
        };
        edit::insert_text(document, second, " ")
    });
    assert_eq!(text(&cleared, "C1"), "13");
}

#[test]
fn numbers_with_indian_groups_are_added() {
    let rows: [&[&str]; 3] = [&["1,23,456"], &["1,23,45,678.50"], &[""]];
    assert_eq!(calculated(&rows, "A3", "SUM(ABOVE)"), "12469134.5");
}

#[test]
fn negative_numbers_in_brackets_are_added() {
    let rows: [&[&str]; 4] = [&["$(12.50)"], &["20"], &["12 24"], &[""]];
    assert_eq!(calculated(&rows, "A4", "SUM(ABOVE)"), "7.5");
}
