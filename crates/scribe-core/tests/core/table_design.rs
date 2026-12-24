use crate::page::Page;
use crate::table::{between_paragraphs, first_table, table_of, three_by_three};
use proptest::prelude::*;
use scribe_core::edit::{self, BorderEdges, Side};
use scribe_core::style::{
    BorderLine, LineStyle, TablePart, TableStyle, TableStyles, built_in_table_styles,
};
use scribe_core::{
    BorderPreset, CellPlace, CellSide, ColorChoice, Id, Look, Rgb, Selection, ShownParts,
    TableLook, attribute,
};
use serde_json::json;

const ROWS: usize = 6;
const COLUMNS: usize = 4;

fn fresh_table() -> Page {
    between_paragraphs(table_of(&[[""; COLUMNS].as_slice(); ROWS]))
}

fn at(page: &Page, row: usize, column: usize) -> Selection {
    let table = first_table(&page.document);
    let cell = table.owner(CellPlace { row, column }).unwrap().id;
    Selection::at(page.document.start_of_cell(cell).unwrap())
}

fn caret(page: &Page) -> Selection {
    at(page, 0, 0)
}

fn none() -> TableStyles {
    TableStyles::default()
}

fn looking<T>(page: &Page, styles: &TableStyles, read: impl FnOnce(&TableLook) -> T) -> T {
    let table = first_table(&page.document);
    read(&page.document.table_look(&table, styles))
}

fn styled(page: &Page, key: &str, styles: &TableStyles) -> Page {
    page.after(|document| edit::apply_table_style(document, caret(page), key, styles))
}

fn showing(page: &Page, part: TablePart) -> Page {
    page.after(|document| edit::show_table_part(document, caret(page), part, true))
}

fn shaded(page: &Page, row: usize, column: usize, color: &str) -> Page {
    let place = at(page, row, column);
    let color = ColorChoice::from_text(color);
    page.after(|document| edit::set_cell_shading(document, place, color, &none()))
}

fn shading_with(page: &Page, styles: &TableStyles, row: usize, column: usize) -> String {
    let table = first_table(&page.document);
    let cell = table.owner(CellPlace { row, column }).unwrap();
    let color = looking(page, styles, |look| look.shading_of(cell));
    color.map_or_else(String::new, |color| color.text().into_owned())
}

fn shading(page: &Page, row: usize, column: usize) -> String {
    shading_with(page, &none(), row, column)
}

fn border(page: &Page, row: usize, column: usize, side: CellSide) -> BorderLine {
    let place = CellPlace { row, column };
    looking(page, &none(), |look| look.border_at(place, side))
}

fn emphasis(page: &Page, styles: &TableStyles, row: usize, column: usize) -> Look {
    looking(page, styles, |look| {
        look.emphasis_at(CellPlace { row, column })
    })
}

fn line(style: LineStyle, width: f64) -> BorderLine {
    BorderLine {
        style,
        width,
        color: None,
    }
}

#[test]
fn a_table_without_a_style_looks_like_a_plain_grid() {
    let page = fresh_table();
    assert_eq!(border(&page, 0, 0, CellSide::Top), BorderLine::HAIRLINE);
    assert_eq!(border(&page, 0, 0, CellSide::Right), BorderLine::HAIRLINE);
    let headed = page.after(|document| edit::toggle_header_rows(document, caret(&page)));
    assert_eq!(shading(&headed, 0, 0), "grey");
    assert_eq!(shading(&headed, 1, 0), "");
}

#[test]
fn a_style_gives_the_header_stripes_and_total_row_their_looks() {
    let page = styled(&fresh_table(), "blue-stripes", &none());
    assert!(edit::has_header_row(&page.document, caret(&page)));
    let page = showing(&page, TablePart::TotalRow);
    let shadings = [0, 1, 2, 3, 5].map(|row| shading(&page, row, 2));
    assert_eq!(shadings, ["#1f5fbf", "blue", "", "blue", ""]);
    let bold = [0, 1, 5].map(|row| emphasis(&page, &none(), row, 0).contains(Look::BOLD));
    assert_eq!(bold, [true, false, true]);
    assert_eq!(border(&page, 4, 1, CellSide::Bottom).width, 1.5);
    assert_eq!(border(&page, 1, 1, CellSide::Right), BorderLine::NONE);
}

#[test]
fn stripes_follow_the_rows_when_one_is_added() {
    let page = styled(&fresh_table(), "green-stripes", &none());
    let second = at(&page, 1, 0);
    let page = page.after(|document| edit::insert_table_row(document, second, Side::Before));
    for row in 1..=ROWS {
        let expected = if row % 2 == 1 { "green" } else { "" };
        assert_eq!(shading(&page, row, 1), expected);
    }
}

#[test]
fn choosing_a_style_replaces_shading_and_borders_but_keeps_the_chosen_parts() {
    let page = showing(&fresh_table(), TablePart::FirstColumn);
    let page = shaded(&page, 2, 1, "yellow");
    let cell = at(&page, 2, 1);
    let double = Some(line(LineStyle::Double, 3.0));
    let page = page.after(|document| edit::set_borders(document, cell, BorderEdges::ALL, double));
    let outer = Some(json!("outer"));
    let page = page.after(|document| {
        edit::set_table_attribute(document, cell, attribute::TABLE_BORDERS, outer)
    });
    let plain = styled(&page, "plain", &none());
    assert_eq!(shading(&plain, 2, 1), "");
    assert_eq!(border(&plain, 2, 1, CellSide::Top), BorderLine::NONE);
    assert!(looking(&plain, &none(), |look| look.shown_parts()).first_column);
    let back = styled(&styled(&plain, "purple-stripes", &none()), "", &none());
    let only_first = ShownParts {
        first_column: true,
        ..ShownParts::default()
    };
    assert_eq!(
        looking(&back, &none(), |look| look.shown_parts()),
        only_first
    );
    assert_eq!(border(&back, 0, 0, CellSide::Top), BorderLine::HAIRLINE);
}

#[test]
fn a_cells_own_shading_and_borders_win_over_the_style() {
    let page = styled(&fresh_table(), "blue-header", &none());
    let page = shaded(&shaded(&page, 0, 1, "yellow"), 2, 1, "red");
    assert_eq!(shading(&page, 0, 1), "yellow");
    let page = shaded(&shaded(&page, 0, 1, ""), 2, 1, "");
    assert_eq!(shading(&page, 0, 1), "");
    assert_eq!(shading(&page, 0, 2), "#1f5fbf");
    let table = first_table(&page.document);
    let plain = table.owner(CellPlace { row: 2, column: 1 }).unwrap();
    assert_eq!(page.document.node(plain.id).unwrap().own_shading(), None);
    let preset = |page: &Page, preset| {
        page.after(|document| edit::apply_border_preset(document, caret(page), preset))
    };
    let bare = preset(&page, Some(BorderPreset::None));
    assert_eq!(border(&bare, 2, 1, CellSide::Top), BorderLine::NONE);
    let all = preset(&bare, None);
    assert_eq!(border(&all, 2, 1, CellSide::Right), BorderLine::HAIRLINE);
}

#[test]
fn changing_one_property_of_a_styled_border_keeps_the_others() {
    let page = styled(&fresh_table(), "blue-header", &none());
    let cell = at(&page, 2, 1);
    let wider = |line| BorderLine { width: 4.0, ..line };
    let page = page
        .after(|document| edit::change_borders(document, cell, BorderEdges::TOP, &none(), wider));
    let top = border(&page, 2, 1, CellSide::Top);
    assert_eq!((top.width, top.color), (4.0, Rgb::from_text("#1f5fbf")));
    let borders = edit::borders_of(&page.document, cell, BorderEdges::TOP, &none());
    assert_eq!(borders, [top]);
}

#[test]
fn a_border_is_written_to_both_cells_it_separates() {
    let page = three_by_three();
    let thick = BorderLine {
        color: Rgb::from_text("#c80000"),
        ..line(LineStyle::Solid, 3.0)
    };
    let set = |page: &Page, block: usize, edges, line| {
        let caret = page.caret(block, 0);
        page.after(|document| edit::set_borders(document, caret, edges, line))
    };
    let drawn = |page: &Page, block: usize| {
        edit::edges_drawn_with(&page.document, page.caret(block, 0), Some(thick), &none())
    };
    let boxed = set(&page, 5, BorderEdges::OUTSIDE, Some(thick));
    assert_eq!(border(&boxed, 1, 0, CellSide::Right), thick);
    assert_eq!(border(&boxed, 0, 1, CellSide::Bottom), thick);
    assert_eq!(border(&boxed, 0, 0, CellSide::Right), BorderLine::HAIRLINE);
    assert_eq!(drawn(&boxed, 5), BorderEdges::OUTSIDE);
    assert_eq!(drawn(&boxed, 4), BorderEdges::RIGHT);
    let removed = set(&boxed, 4, BorderEdges::RIGHT, Some(BorderLine::NONE));
    assert_eq!(border(&removed, 1, 1, CellSide::Left), BorderLine::NONE);
    let cleared = set(&boxed, 5, BorderEdges::ALL, None);
    assert_eq!(cleared.document, page.document);
}

#[test]
fn inside_borders_of_the_selected_cells_differ_from_the_outside() {
    let page = three_by_three();
    let area = page.whole(1, 5);
    let dotted = line(LineStyle::Dotted, 1.0);
    let changed = page.after(|document| {
        edit::set_borders(document, area, BorderEdges::INSIDE_VERTICAL, Some(dotted))
    });
    let drawn =
        |page: &Page, area, line| edit::edges_drawn_with(&page.document, area, line, &none());
    let borders = |edges| edit::borders_of(&changed.document, area, edges, &none());
    assert_eq!(
        drawn(&changed, area, Some(dotted)),
        BorderEdges::INSIDE_VERTICAL
    );
    assert_eq!(borders(BorderEdges::INSIDE_VERTICAL), [dotted]);
    assert_eq!(borders(BorderEdges::ALL).len(), 2);
    changed.assert_unchanged_by(|document| {
        edit::change_borders(document, area, BorderEdges::ALL, &none(), |line| line)
    });
    assert_eq!(drawn(&changed, area, None), BorderEdges::ALL);
    let outer = Some(BorderPreset::Outer);
    let outlined = page.after(|document| edit::apply_border_preset(document, area, outer));
    assert_eq!(drawn(&outlined, area, None), BorderEdges::OUTSIDE);
    let last = outlined.caret(9, 0);
    assert_eq!(drawn(&outlined, last, None), BorderEdges::OUTSIDE);
}

#[test]
fn a_border_preset_for_the_whole_table_replaces_the_borders_of_its_cells() {
    let page = three_by_three();
    let double = Some(line(LineStyle::Double, 1.0));
    let middle = page.caret(5, 0);
    let boxed =
        page.after(|document| edit::set_borders(document, middle, BorderEdges::ALL, double));
    let preset = |page: &Page, preset| {
        page.after(|document| edit::apply_border_preset(document, page.caret(1, 0), preset))
    };
    let bare = preset(&boxed, Some(BorderPreset::None));
    let all = bare.whole(1, 9);
    let drawn = edit::edges_drawn_with(&bare.document, all, None, &none());
    assert_eq!(drawn, BorderEdges::NONE);
    assert_eq!(preset(&bare, None).document, page.document);
}

#[test]
fn as_many_header_rows_are_marked_as_are_selected_from_the_top() {
    let page = three_by_three();
    let headers = |page: &Page| first_table(&page.document).header_row_count();
    let toggled = |page: &Page, selection| {
        page.after(|document| edit::toggle_header_rows(document, selection))
    };
    assert_eq!(headers(&toggled(&page, page.whole(1, 6))), 2);
    let one = toggled(&page, page.caret(5, 0));
    assert_eq!(headers(&one), 1);
    assert_eq!(headers(&toggled(&one, one.caret(9, 0))), 0);
}

fn saved_as_style(page: &Page, styles: &mut TableStyles) -> String {
    let id = Id::generate();
    let style = looking(page, &none(), |look| look.to_style());
    assert!(styles.add(id, "Mine", style));
    id.to_string()
}

#[test]
fn a_style_saved_from_a_table_gives_another_table_the_same_look() {
    let parts = [
        TablePart::TotalRow,
        TablePart::FirstColumn,
        TablePart::LastColumn,
    ];
    for built_in in built_in_table_styles() {
        for shown in 0..1 << parts.len() {
            let page = styled(&fresh_table(), &built_in.key, &none());
            let chosen = parts.iter().enumerate();
            let page = chosen
                .filter(|(bit, _)| shown & (1 << bit) != 0)
                .fold(page, |page, (_, part)| showing(&page, *part));
            let mut styles = none();
            let key = saved_as_style(&page, &mut styles);
            let restyled = styled(&page, &key, &styles);
            let look = |page: &Page, styles: &TableStyles, row, column| {
                let place = CellPlace { row, column };
                looking(page, styles, |look| {
                    (
                        CellSide::ALL.map(|side| look.border_at(place, side)),
                        look.emphasis_at(place),
                        look.styled_shading(place),
                    )
                })
            };
            for row in 0..ROWS {
                for column in 0..COLUMNS {
                    assert_eq!(
                        look(&restyled, &styles, row, column),
                        look(&page, &none(), row, column),
                        "{} with {shown:b} at {row}, {column}",
                        built_in.key
                    );
                }
            }
        }
    }
}

#[test]
fn a_table_coloured_by_hand_becomes_a_style_with_stripes() {
    let page = fresh_table();
    let mut page = page.after(|document| edit::toggle_header_rows(document, caret(&page)));
    for column in 0..COLUMNS {
        page = shaded(&page, 0, column, "#112233");
        page = shaded(&page, 2, column, "yellow");
        page = shaded(&page, 4, column, "yellow");
        let start = at(&page, 0, column);
        page = page.after(|document| edit::insert_text(document, start, "Name"));
        let mut word = start;
        word.caret.offset.0 = 4;
        page = page.after(|document| edit::toggle_look(document, word, Look::ITALIC));
    }
    let mut styles = none();
    let key = saved_as_style(&page, &mut styles);
    let saved = styles.style(&key);
    assert!(saved.striped && saved.header);
    let other = styled(&fresh_table(), &key, &styles);
    let shadings = [0, 1, 2, 5].map(|row| shading_with(&other, &styles, row, 1));
    assert_eq!(shadings, ["#112233", "", "yellow", ""]);
    assert!(emphasis(&other, &styles, 0, 0).contains(Look::ITALIC));
}

#[test]
fn a_style_saved_from_a_table_with_one_striped_row_keeps_its_stripes() {
    let mut page = styled(&fresh_table(), "blue-stripes", &none());
    for row in (2..ROWS).rev() {
        let last = at(&page, row, 0);
        page = page.after(|document| edit::delete_table_rows(document, last));
    }
    let mut styles = none();
    let key = saved_as_style(&page, &mut styles);
    let larger = styled(&fresh_table(), &key, &styles);
    assert_eq!(shading_with(&larger, &styles, 1, 0), "blue");
    assert_eq!(shading_with(&larger, &styles, 2, 0), "");
}

#[test]
fn small_tables_can_be_saved_as_a_style() {
    for (rows, columns) in [(1, 1), (1, 2), (2, 1), (2, 2)] {
        let cells = vec![""; columns];
        let page = between_paragraphs(table_of(&vec![cells.as_slice(); rows]));
        let page = TablePart::ALL
            .into_iter()
            .fold(page, |page, part| showing(&page, part));
        let page = styled(&page, "blue-stripes", &none());
        let saved: TableStyle = looking(&page, &none(), |look| look.to_style());
        assert!(saved.own(TablePart::TotalRow).bold);
    }
}

proptest! {
    #[test]
    fn borders_that_are_set_are_the_borders_shown(
        blocks in any::<[u8; 4]>(), chosen in 0_u8..64, width in 0_u8..4,
    ) {
        let [a, b, c, d] = blocks.map(|block| 1 + usize::from(block) % 9);
        let page = three_by_three();
        let kinds = [
            BorderEdges::TOP,
            BorderEdges::RIGHT,
            BorderEdges::BOTTOM,
            BorderEdges::LEFT,
            BorderEdges::INSIDE_HORIZONTAL,
            BorderEdges::INSIDE_VERTICAL,
        ];
        let edges = kinds.into_iter().enumerate();
        let edges = edges.filter(|(bit, _)| chosen & (1 << bit) != 0);
        let edges = edges.fold(BorderEdges::NONE, |all, (_, kind)| all | kind);
        let first = Some(line(LineStyle::Double, 2.0));
        let page = page.after(|document| {
            edit::set_borders(document, page.between((a, 0), (b, 0)), BorderEdges::ALL, first)
        });
        let area = page.between((c, 0), (d, 0));
        let dashed = line(LineStyle::Dashed, f64::from(width));
        let page = page.after(|document| edit::set_borders(document, area, edges, Some(dashed)));
        for shown in edit::borders_of(&page.document, area, edges, &none()) {
            prop_assert_eq!(shown, dashed);
        }
    }
}
