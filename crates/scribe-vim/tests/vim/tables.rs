use crate::containers::{paragraph, table, with_tables};
use crate::host::{TestHost, run};
use scribe_core::{Document, Marks, NodeKind, Position, Selection};
use scribe_vim::{Engine, Mode, control};

pub fn one_table() -> TestHost {
    let mut nodes = vec![paragraph("one")];
    nodes.extend(table(["aaa", "bbb", "ccc", "ddd"]));
    nodes.push(paragraph("two"));
    TestHost::of(nodes)
}

pub fn with_footnotes() -> TestHost {
    let mut host = TestHost::new("|one two\nthree");
    for (block, offset) in [(1, 5), (0, 3)] {
        host.go_to(block, offset);
        let selection = host.selection;
        let mut engine = Engine::default();
        host.edit(&mut engine, |document| {
            scribe_core::edit::insert_footnote(document, selection, &Marks::default())
        });
    }
    TestHost::showing(host.document().clone())
}

fn texts(host: &TestHost) -> String {
    host.document().plain_text().replace('\n', "|")
}

fn place(host: &TestHost) -> (usize, u32) {
    let caret = host.selection.caret;
    let block = host.document().block_index(caret.node).unwrap();
    (block, caret.offset.0)
}

fn tables_in(document: &Document) -> usize {
    let mut tables: Vec<_> = document
        .blocks()
        .filter_map(|node| document.table_at(node.id))
        .map(|table| table.id())
        .collect();
    tables.dedup();
    tables.len()
}

fn chosen(host: &TestHost) -> usize {
    host.document().selected_cells(host.selection).len()
}

type Step<'s> = ((usize, u32), &'s str, (usize, u32));

fn check_places(steps: &[Step<'_>]) {
    for (from, keys, to) in steps {
        let mut host = one_table();
        host.go_to(from.0, from.1);
        run(&mut host, &mut Engine::default(), keys);
        assert_eq!(place(&host), *to, "{keys} from {from:?}");
    }
}

#[test]
fn h_and_l_cross_into_the_cell_beside_in_the_same_row() {
    check_places(&[
        ((1, 0), "3l", (2, 0)),
        ((2, 0), "h", (1, 2)),
        ((1, 2), "9l", (2, 2)),
        ((3, 0), "h", (3, 0)),
        ((5, 0), "9l", (5, 2)),
    ]);
    let mut host = one_table();
    host.go_to(3, 0);
    run(&mut host, &mut Engine::default(), "d9l");
    assert_eq!(texts(&host), "one|aaa|bbb||ddd|two");
}

#[test]
fn rows_and_cells_have_motions() {
    check_places(&[
        ((2, 1), "]r", (4, 0)),
        ((4, 0), "]r", (4, 0)),
        ((4, 0), "[r", (2, 0)),
        ((2, 0), "]|", (3, 0)),
        ((3, 0), "2[|", (1, 0)),
        ((0, 0), "]r]|", (0, 0)),
    ]);
}

#[test]
fn cell_objects_work_with_operators() {
    let mut host = one_table();
    let mut engine = Engine::default();
    host.go_to(2, 1);
    run(&mut host, &mut engine, "dic");
    assert_eq!(texts(&host), "one|aaa||ccc|ddd|two");
    run(&mut host, &mut engine, "dac");
    assert_eq!(texts(&host), "one|two");
    run(&mut host, &mut engine, "dic");
    assert_eq!(texts(&host), "one|two");
}

#[test]
fn table_objects_work_with_operators() {
    for (keys, expected) in [
        ("dir", "one|||ccc|ddd|two"),
        ("diC", "one||bbb||ddd|two"),
        ("dit", "one|||||two"),
        ("dat", "one|two"),
        ("datu", "one|aaa|bbb|ccc|ddd|two"),
        ("gUaC", "one|AAA|bbb|CCC|ddd|two"),
        ("cirnew<Esc>", "one|new||ccc|ddd|two"),
        ("viCd", "one||bbb||ddd|two"),
    ] {
        let mut host = one_table();
        host.go_to(1, 0);
        run(&mut host, &mut Engine::default(), keys);
        assert_eq!(texts(&host), expected, "{keys}");
        assert_eq!(host.document().validate(), Ok(()), "{keys}");
    }
}

#[test]
fn a_rectangle_of_cells_is_emptied_and_not_the_cells_between() {
    let mut host = one_table();
    let mut engine = Engine::default();
    host.selection = Selection {
        anchor: host.at(1, 0),
        caret: host.at(3, 3),
    };
    run(&mut host, &mut engine, "d");
    assert_eq!(texts(&host), "one||bbb||ddd|two");
    assert_eq!(engine.mode(), Mode::Normal);
}

#[test]
fn a_selection_starting_inside_a_cell_ends_in_the_emptied_cell() {
    for (keys, mode) in [("vjc", Mode::Insert), ("vjd", Mode::Normal)] {
        let mut host = one_table();
        let mut engine = Engine::default();
        host.go_to(1, 2);
        run(&mut host, &mut engine, keys);
        assert_eq!(texts(&host), "one|||ccc|ddd|two", "{keys}");
        assert_eq!((place(&host), engine.mode()), ((1, 0), mode), "{keys}");
    }
}

#[test]
fn control_v_selects_cells_and_moves_by_whole_cells() {
    let mut host = one_table();
    let mut engine = Engine::default();
    let selected = |host: &TestHost| {
        let at = |place: Position| (host.document().block_index(place.node), place.offset.0);
        (at(host.selection.anchor), at(host.selection.caret))
    };
    host.go_to(1, 1);
    engine.feed(&mut host, control('v'));
    assert_eq!(engine.mode(), Mode::VisualCells);
    assert_eq!(selected(&host), ((Some(1), 0), (Some(1), 3)));
    for (keys, cells) in [("l", 2), ("j", 4), ("l", 4)] {
        run(&mut host, &mut engine, keys);
        assert_eq!(chosen(&host), cells, "{keys}");
    }
    run(&mut host, &mut engine, "ggh");
    assert_eq!(selected(&host), ((Some(1), 0), (Some(1), 3)));
    for (keys, cells) in [("G$", 4), ("0", 2)] {
        run(&mut host, &mut engine, keys);
        assert_eq!(chosen(&host), cells, "{keys}");
    }
    run(&mut host, &mut engine, "v");
    assert_eq!(engine.mode(), Mode::Visual);
    assert_eq!(selected(&host), ((Some(3), 0), (Some(3), 1)));
    run(&mut host, &mut engine, "<C-v>");
    assert_eq!(selected(&host), ((Some(3), 0), (Some(3), 3)));
    run(&mut host, &mut engine, "<C-v>");
    assert_eq!(engine.mode(), Mode::Normal);
    assert!(host.selection.is_empty());
}

#[test]
fn control_v_outside_a_table_is_plain_visual_mode() {
    let mut host = one_table();
    let mut engine = Engine::default();
    run(&mut host, &mut engine, "<C-v>");
    assert_eq!(engine.mode(), Mode::Visual);
}

#[test]
fn operators_on_selected_cells_empty_copy_and_replace_them() {
    let mut host = one_table();
    let mut engine = Engine::default();
    host.go_to(1, 1);
    run(&mut host, &mut engine, "<C-v>y");
    assert_eq!(engine.mode(), Mode::Normal);
    host.go_to(4, 2);
    run(&mut host, &mut engine, "p");
    assert_eq!(texts(&host), "one|aaa|bbb|ccc|dddaaa|two");
    run(&mut host, &mut engine, "<C-v>p");
    assert_eq!(texts(&host), "one|aaa|bbb|ccc|aaa|two");
    host.go_to(2, 0);
    run(&mut host, &mut engine, "<C-v>jd");
    assert_eq!(texts(&host), "one|aaa||ccc||two");
    host.go_to(2, 0);
    run(&mut host, &mut engine, "<C-v>hc");
    assert_eq!(engine.mode(), Mode::Insert);
    assert_eq!(texts(&host), "one|||ccc||two");
    assert_eq!(place(&host).0, 1);
}

#[test]
fn changing_case_leaves_cells_beside_the_selection_alone() {
    let mut host = one_table();
    host.go_to(1, 0);
    run(&mut host, &mut Engine::default(), "<C-v>jU");
    assert_eq!(texts(&host), "one|AAA|bbb|CCC|ddd|two");
}

#[test]
fn several_cells_become_a_table_outside_tables() {
    for keys in ["<C-v>jyGp", "yaCGp", "yaCggP"] {
        let mut host = one_table();
        host.go_to(1, 0);
        run(&mut host, &mut Engine::default(), keys);
        assert_eq!(tables_in(host.document()), 2, "{keys}");
        let copied = texts(&host).matches("aaa|ccc").count();
        assert_eq!(copied, 1, "{keys}: {}", texts(&host));
        assert_eq!(host.document().validate(), Ok(()), "{keys}");
    }
}

#[test]
fn a_chapter_with_a_table_is_copied_whole() {
    let mut host = one_table();
    run(&mut host, &mut Engine::default(), "VGyGp");
    assert_eq!(tables_in(host.document()), 2);
    assert_eq!(
        texts(&host).matches("one|aaa|bbb|ccc|ddd|two").count(),
        2,
        "{}",
        texts(&host)
    );
}

#[test]
fn a_copied_table_can_be_copied_again_with_its_chapter() {
    let mut host = one_table();
    let mut engine = Engine::default();
    host.go_to(1, 0);
    run(&mut host, &mut engine, "<C-v>jjy");
    host.go_to(5, 0);
    run(&mut host, &mut engine, "p");
    assert_eq!(tables_in(host.document()), 2);
    host.go_to(0, 0);
    run(&mut host, &mut engine, "VGyGp");
    assert_eq!(tables_in(host.document()), 4);
    assert_eq!(host.document().validate(), Ok(()));
}

#[test]
fn the_text_of_a_single_cell_is_put_as_text() {
    let mut host = one_table();
    let mut engine = Engine::default();
    host.go_to(3, 0);
    run(&mut host, &mut engine, "<C-v>y");
    host.go_to(0, 0);
    run(&mut host, &mut engine, "p");
    assert_eq!(texts(&host), "occcne|aaa|bbb|ccc|ddd|two");
}

#[test]
fn a_line_copied_in_a_cell_is_put_into_the_same_cell() {
    let mut host = one_table();
    host.go_to(2, 0);
    run(&mut host, &mut Engine::default(), "yyp");
    assert_eq!(texts(&host), "one|aaa|bbb|bbb|ccc|ddd|two");
    let parent = |block: usize| host.document().block_at(block).unwrap().parent;
    assert_eq!(parent(3), parent(2));
}

#[test]
fn the_visual_selection_extends_over_whole_columns_and_rows() {
    let mut host = one_table();
    let mut engine = Engine::default();
    host.go_to(1, 0);
    run(&mut host, &mut engine, "vaC");
    assert_eq!(chosen(&host), 2);
    run(&mut host, &mut engine, "lll");
    assert_eq!(chosen(&host), 4);
    run(&mut host, &mut engine, "<Esc>");
    host.go_to(1, 0);
    run(&mut host, &mut engine, "Vjj");
    assert_eq!(chosen(&host), 4);
}

#[test]
fn removing_rows_and_columns_is_not_available_yet() {
    for keys in ["dar", "daC", "vaCd", "yaCp"] {
        let mut host = one_table();
        host.go_to(1, 0);
        run(&mut host, &mut Engine::default(), keys);
        assert_eq!(texts(&host), "one|aaa|bbb|ccc|ddd|two", "{keys}");
        assert_eq!(host.messages.len(), 1, "{keys}");
    }
}

#[test]
fn visual_modes_end_when_the_selection_is_changed_from_outside() {
    for keys in ["<C-v>l", "vl", "V"] {
        let mut host = with_tables();
        let mut engine = Engine::default();
        host.go_to(1, 0);
        run(&mut host, &mut engine, keys);
        assert!(engine.mode().is_visual());
        host.go_to(4, 0);
        engine.follow_host_selection(&mut host);
        assert_eq!(engine.mode(), Mode::Normal, "{keys}");
        assert_eq!(place(&host), (4, 0));
    }
}

#[test]
fn footnote_motions_go_from_mark_to_mark() {
    let mut host = with_footnotes();
    let notes = |document: &Document| {
        let roots = document.roots().iter();
        roots
            .filter_map(|id| document.node(*id))
            .filter(|node| node.kind == NodeKind::Notes)
            .count()
    };
    assert_eq!(notes(host.document()), 1);
    let mut engine = Engine::default();
    host.go_to(0, 0);
    for (keys, to) in [
        ("]f", (0, 3)),
        ("]f", (1, 5)),
        ("]f", (1, 5)),
        ("[f", (0, 3)),
        ("gg2]f", (1, 5)),
    ] {
        run(&mut host, &mut engine, keys);
        assert_eq!(place(&host), to, "{keys}");
    }
}
