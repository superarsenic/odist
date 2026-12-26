use crate::desk::Desk;
use gpui::TestAppContext;
use scribe_app::editor::{InputMode, TableCommand};
use scribe_app::platform::{Language, use_language};
use scribe_commands::{Command, Condition};
use scribe_core::style::Shading;
use scribe_core::{
    BorderPreset, ColorChoice, NamedColor, Node, NodeKind, StyleRef, TableAlignment, TableCell,
    TextDirection, VerticalAlignment,
};
use std::collections::HashSet;

const TWO_BY_TWO: &str = "a\tb\nc\td";

struct Finnish;

impl Language for Finnish {
    fn preferred(&self) -> Option<String> {
        Some("fi-FI".to_owned())
    }
}

impl Desk {
    fn cells(&mut self) -> Vec<Vec<String>> {
        self.page(|page| {
            let document = page.document();
            let Some(table) = document.table_around(page.selection()) else {
                return Vec::new();
            };
            let text = |cell: &TableCell| {
                let paragraphs = document.siblings(Some(cell.id)).iter();
                let nodes = paragraphs.filter_map(|id| document.node(*id));
                let texts: Vec<&str> = nodes.map(|node| node.text().unwrap().as_str()).collect();
                texts.join("|")
            };
            (0..table.row_count())
                .map(|row| table.cells_of_row(row).iter().map(text).collect())
                .collect()
        })
    }

    fn table(&mut self) -> Node {
        self.page(|page| {
            let table = page.document().table_around(page.selection()).unwrap();
            page.document().node(table.id()).unwrap().as_ref().clone()
        })
    }

    fn cell(&mut self) -> Node {
        self.page(|page| {
            let caret = page.selection().caret.node;
            let table = page.document().table_at(caret).unwrap();
            let cell = page.document().cell_holding(&table, caret).unwrap().id;
            page.document().node(cell).unwrap().as_ref().clone()
        })
    }

    fn table_count(&mut self) -> usize {
        self.page(|page| {
            let document = page.document();
            let blocks = document.blocks();
            let around = blocks.flat_map(|block| document.ancestors(block.id));
            let tables = around.filter(|node| node.kind == NodeKind::Table);
            tables.map(|node| node.id).collect::<HashSet<_>>().len()
        })
    }

    fn is_on(&mut self, id: &str) -> bool {
        let command = TableCommand::called(id).unwrap();
        self.page(|page| page.is_on_in_table(command))
    }

    pub fn meets(&mut self, condition: Condition) -> bool {
        self.page(|page| page.meets(condition))
    }
}

#[gpui::test]
fn a_new_table_has_three_rows_and_columns_and_the_caret_in_its_first_cell(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["Text"], cx);
    assert!(desk.meets(Condition::CanHoldTable));
    assert!(!desk.meets(Condition::InTable));
    assert!(!desk.meets(Condition::CanNestTable));
    desk.press("ctrl-alt-t");
    assert_eq!(desk.cells(), vec![vec![String::new(); 3]; 3]);
    assert!(desk.meets(Condition::InTable));
    assert!(desk.meets(Condition::CanNestTable));
    desk.write("x");
    assert_eq!(desk.cells()[0][0], "x");
    desk.run("editor.table.delete");
    assert_eq!(desk.table_count(), 0);
    assert_eq!(desk.node(0).text().unwrap().as_str(), "Text");
}

#[gpui::test]
fn tab_moves_through_the_cells_and_adds_a_row_after_the_last(cx: &mut TestAppContext) {
    let mut desk = Desk::of_cells(TWO_BY_TWO, cx);
    desk.put_caret(0, 0);
    desk.press("tab");
    assert_eq!(desk.caret(), (1, 1));
    desk.press("tab tab");
    assert_eq!(desk.caret(), (3, 1));
    desk.press("shift-tab");
    assert_eq!(desk.caret(), (2, 1));
    desk.press("tab tab");
    assert_eq!(desk.caret(), (4, 0));
    assert_eq!(desk.cells().len(), 3);
    desk.press("ctrl-z");
    assert_eq!(desk.cells(), [["a", "b"], ["c", "d"]]);
    assert_eq!(desk.caret(), (3, 1));
    desk.put_caret(0, 1);
    desk.press("shift-tab");
    assert_eq!(desk.caret(), (0, 1));
}

#[gpui::test]
fn tab_adds_no_row_while_keys_are_commands(cx: &mut TestAppContext) {
    let mut desk = Desk::of_cells(TWO_BY_TWO, cx);
    desk.put_caret(3, 0);
    let view = desk.view.clone();
    desk.cx.update(|_, cx| {
        view.update(cx, |view, cx| view.set_input_mode(InputMode::Commands, cx));
    });
    desk.press("tab");
    assert_eq!(desk.cells().len(), 2);
}

#[gpui::test]
fn rows_and_columns_are_added_copied_moved_and_deleted(cx: &mut TestAppContext) {
    let mut desk = Desk::of_cells(TWO_BY_TWO, cx);
    desk.put_caret(0, 0);
    for (command, expected) in [
        ("rowBelow", "a,b;,;c,d"),
        ("rowAbove", ",;a,b;c,d"),
        ("columnAfter", "a,,b;c,,d"),
        ("columnBefore", ",a,b;,c,d"),
        ("duplicateRow", "a,b;a,b;c,d"),
        ("duplicateColumn", "a,a,b;c,c,d"),
        ("moveRowDown", "c,d;a,b"),
        ("moveColumnRight", "b,a;d,c"),
        ("deleteRow", "c,d"),
        ("deleteColumn", "b;d"),
    ] {
        let id = format!("editor.table.{command}");
        desk.run(Command::find(&id).unwrap().id);
        let rows: Vec<String> = desk.cells().iter().map(|row| row.join(",")).collect();
        assert_eq!(rows.join(";"), expected, "{command}");
        desk.press("ctrl-z");
        assert_eq!(desk.cells(), [["a", "b"], ["c", "d"]], "{command}");
        desk.put_caret(0, 0);
    }
}

#[gpui::test]
fn alt_shift_and_an_arrow_move_rows_and_columns(cx: &mut TestAppContext) {
    let mut desk = Desk::of_cells(TWO_BY_TWO, cx);
    desk.put_caret(0, 0);
    desk.press("alt-shift-down");
    assert_eq!(desk.cells(), [["c", "d"], ["a", "b"]]);
    desk.press("alt-shift-right");
    assert_eq!(desk.cells(), [["d", "c"], ["b", "a"]]);
    desk.press("alt-shift-up alt-shift-left");
    assert_eq!(desk.cells(), [["a", "b"], ["c", "d"]]);
    desk.press("alt-shift-up");
    assert_eq!(desk.cells(), [["a", "b"], ["c", "d"]]);
}

#[gpui::test]
fn cells_rows_and_columns_are_selected_merged_and_split(cx: &mut TestAppContext) {
    let mut desk = Desk::of_cells(TWO_BY_TWO, cx);
    desk.put_caret(0, 0);
    assert!(!desk.meets(Condition::CanMergeCells));
    desk.run("editor.table.selectCell");
    assert_eq!((desk.anchor(), desk.caret()), ((0, 0), (0, 1)));
    desk.run("editor.table.selectColumn");
    assert_eq!((desk.anchor(), desk.caret()), ((0, 0), (2, 1)));
    desk.put_caret(0, 0);
    desk.run("editor.table.selectTable");
    assert_eq!((desk.anchor(), desk.caret()), ((0, 0), (3, 1)));
    desk.put_caret(0, 0);
    desk.run("editor.table.selectRow");
    assert_eq!((desk.anchor(), desk.caret()), ((0, 0), (1, 1)));
    assert!(desk.meets(Condition::CanMergeCells));
    desk.run("editor.table.merge");
    assert_eq!(desk.cells()[0].len(), 1);
    assert!(desk.meets(Condition::CanSplitCell));
    desk.run("editor.table.split");
    assert_eq!(desk.cells()[0].len(), 2);
}

#[gpui::test]
fn paragraphs_become_a_table_and_paragraphs_again(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["a;b", "c;d"], cx);
    desk.select((0, 0), (1, 3));
    assert!(desk.meets(Condition::CanBecomeTable));
    desk.run("editor.table.fromText");
    assert_eq!(desk.cells(), [["a", "b"], ["c", "d"]]);
    desk.run("editor.table.toText");
    assert_eq!(desk.table_count(), 0);
}

#[gpui::test]
fn tables_are_split_and_joined(cx: &mut TestAppContext) {
    let mut desk = Desk::of_cells(TWO_BY_TWO, cx);
    desk.put_caret(0, 0);
    assert!(!desk.meets(Condition::CanSplitTable));
    desk.put_caret(2, 0);
    desk.run("editor.table.splitTable");
    assert_eq!(desk.table_count(), 2);
    desk.put_caret(0, 0);
    assert!(desk.meets(Condition::CanJoinTables));
    desk.run("editor.table.joinTables");
    assert_eq!(desk.cells(), [["a", "b"], ["c", "d"]]);
}

#[gpui::test]
fn rows_are_sorted_in_the_order_of_the_language(cx: &mut TestAppContext) {
    cx.update(|cx| use_language(Finnish, cx));
    let mut desk = Desk::of_cells("öljy\t1\nZebra\t2\näiti\t3\nauto 10\t4\nauto 9\t5", cx);
    desk.put_caret(0, 0);
    assert!(desk.meets(Condition::CanSortRows));
    desk.run("editor.table.sortAscending");
    let first = |rows: Vec<Vec<String>>| rows.into_iter().map(|row| row[0].clone());
    let sorted: Vec<String> = first(desk.cells()).collect();
    assert_eq!(sorted, ["auto 9", "auto 10", "Zebra", "äiti", "öljy"]);
    desk.run("editor.table.sortDescending");
    let sorted: Vec<String> = first(desk.cells()).collect();
    assert_eq!(sorted, ["öljy", "äiti", "Zebra", "auto 10", "auto 9"]);
}

#[gpui::test]
fn a_sum_and_a_caption_are_added(cx: &mut TestAppContext) {
    let mut desk = Desk::of_cells("one\t1\ntwo\t2\nboth\t", cx);
    desk.put_caret(5, 0);
    desk.run("editor.table.sum");
    assert_eq!(desk.cells()[2], ["both", "3"]);
    desk.run("editor.table.caption");
    assert_eq!(desk.node(0).style, StyleRef::Caption);
    assert_eq!(desk.node(0).text().unwrap().as_str(), "Table 1: ");
    assert_eq!(desk.caret(), (0, 9));
}

#[gpui::test]
fn the_look_of_a_table_and_its_cells_is_switched(cx: &mut TestAppContext) {
    let mut desk = Desk::of_cells(TWO_BY_TWO, cx);
    desk.put_caret(0, 0);
    for id in [
        "editor.table.headerRow",
        "editor.table.rowBreaks",
        "editor.table.totalRow",
        "editor.table.stripedRows",
        "editor.table.stripedColumns",
        "editor.table.firstColumn",
        "editor.table.lastColumn",
    ] {
        let before = desk.is_on(id);
        desk.run(id);
        assert_eq!(desk.is_on(id), !before, "{id}");
        desk.run(id);
        assert_eq!(desk.is_on(id), before, "{id}");
    }
    desk.run("editor.table.style.blue-stripes");
    assert_eq!(desk.table().table_style_key(), "blue-stripes");
    assert!(desk.is_on("editor.table.style.blue-stripes"));
    desk.run("editor.table.style.simple");
    assert_eq!(desk.table().table_style_key(), "");
    desk.run("editor.table.borders.outer");
    assert_eq!(desk.table().border_preset(), Some(BorderPreset::Outer));
    desk.run("editor.table.borders.all");
    assert_eq!(desk.table().border_preset(), None);
    desk.run("editor.table.shade.blue");
    let blue = Shading::Color(ColorChoice::Named(NamedColor::Blue));
    assert_eq!(desk.cell().own_shading(), Some(blue));
    desk.run("editor.table.shade.none");
    assert_eq!(desk.cell().own_shading(), Some(Shading::None));
    desk.run("editor.table.alignBottom");
    assert_eq!(desk.cell().vertical_alignment(), VerticalAlignment::Bottom);
    desk.run("editor.table.alignTop");
    assert_eq!(desk.cell().vertical_alignment(), VerticalAlignment::Top);
    desk.run("editor.table.textDown");
    assert_eq!(desk.cell().text_direction(), TextDirection::Downwards);
    desk.run("editor.table.textAcross");
    assert_eq!(desk.cell().text_direction(), TextDirection::Across);
}

#[gpui::test]
fn a_table_is_placed_and_takes_the_whole_width_again(cx: &mut TestAppContext) {
    let mut desk = Desk::of_cells(TWO_BY_TWO, cx);
    desk.put_caret(0, 0);
    desk.change(|page| {
        let (document, selection) = (page.document(), page.selection());
        let table = document.table_around(selection).unwrap().id();
        let edit = scribe_core::edit::set_column_shares(document, selection, table, &[0.2, 0.3]);
        page.commit_as_given(edit).unwrap();
    });
    let shares = |desk: &mut Desk| {
        desk.page(|page| {
            let table = page.document().table_around(page.selection()).unwrap();
            page.document().column_shares(&table)
        })
    };
    desk.run("editor.table.placeCenter");
    assert_eq!(desk.table().table_alignment(), TableAlignment::Center);
    desk.run("editor.table.placeRight");
    assert_eq!(desk.table().table_alignment(), TableAlignment::End);
    assert!((shares(&mut desk).iter().sum::<f64>() - 0.5).abs() < 0.001);
    desk.run("editor.table.fitPage");
    assert!((shares(&mut desk).iter().sum::<f64>() - 1.0).abs() < 0.001);
    assert!((shares(&mut desk)[0] - 0.4).abs() < 0.001);
    desk.run("editor.table.distributeColumns");
    assert!((shares(&mut desk)[0] - 0.5).abs() < 0.001);
}

#[gpui::test]
fn cells_are_pasted_as_a_table_inside_a_cell(cx: &mut TestAppContext) {
    let mut desk = Desk::of_cells(TWO_BY_TWO, cx);
    desk.put_caret(0, 1);
    desk.put_on_clipboard("x\ty\nz\tw");
    desk.run("editor.table.pasteNested");
    assert_eq!(desk.table_count(), 2);
}

#[gpui::test]
fn a_table_fits_its_content_and_its_rows_become_equally_tall(cx: &mut TestAppContext) {
    let long = "several words that do not fit on a line ".repeat(8);
    let mut desk = Desk::of_cells(&format!("a\tb\nc\t{long}"), cx);
    desk.put_caret(0, 0);
    desk.run("editor.table.fitContent");
    let shares = desk.page(|page| {
        let table = page.document().table_around(page.selection()).unwrap();
        page.document().column_shares(&table)
    });
    assert!(shares[0] < 0.1, "{shares:?}");
    assert!(shares[1] > 0.8, "{shares:?}");
    desk.run("editor.table.distributeRows");
    let heights = desk.page(|page| {
        let table = page.document().table_around(page.selection()).unwrap();
        [0, 1].map(|row| {
            let row = page.document().node(table.row_id(row).unwrap()).unwrap();
            row.minimum_row_height()
        })
    });
    assert!(heights[0] > 30.0, "{heights:?}");
    assert_eq!(heights[0], heights[1]);
    desk.press("ctrl-z ctrl-z");
    assert_eq!(desk.table(), {
        desk.run("editor.table.resetSizes");
        desk.table()
    });
}

#[gpui::test]
fn formulas_follow_the_typing_and_are_undone_with_it(cx: &mut TestAppContext) {
    let mut desk = Desk::of_cells("2\t\n\t\n\t", cx);
    desk.put_caret(4, 0);
    desk.run("editor.table.sum");
    assert_eq!(desk.cells()[2][0], "2");
    desk.put_caret(2, 0);
    desk.write("40");
    assert_eq!((&*desk.cells()[1][0], &*desk.cells()[2][0]), ("40", "42"));
    desk.press("ctrl-z");
    assert_eq!((&*desk.cells()[1][0], &*desk.cells()[2][0]), ("", "2"));
}
