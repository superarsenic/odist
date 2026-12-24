use crate::page::Page;
use crate::table::{between_paragraphs, first_table, table_of, three_by_three};
use crate::table_edit::{cell_of, row_of, with_attribute};
use scribe_core::style::{
    BorderLine, LineStyle, MAX_BORDER_WIDTH, Shading, TablePart, TableStyles, built_in_table_styles,
};
use scribe_core::{
    CellPadding, CellPlace, CellSide, ColorChoice, Look, MAX_ROW_HEIGHT, NamedColor, Rgb,
    ShownParts, TableAlignment, TableLook, TextDirection, VerticalAlignment, attribute,
};
use serde_json::{Value, json};

const ROWS: usize = 6;
const COLUMNS: usize = 4;

fn styled(key: &str, parts: &str) -> Page {
    let page = between_paragraphs(table_of(&[["x"; COLUMNS].as_slice(); ROWS]));
    let table = first_table(&page.document).id();
    let page = with_attribute(&page, table, attribute::TABLE_STYLE, json!(key));
    let page = with_attribute(&page, table, attribute::SHOWN_PARTS, json!(parts));
    with_attribute(&page, row_of(&page, 0), attribute::HEADER, json!("true"))
}

fn looking<T>(page: &Page, read: impl FnOnce(&TableLook) -> T) -> T {
    let table = first_table(&page.document);
    read(&page.document.table_look(&table, &TableStyles::default()))
}

fn border(page: &Page, row: usize, column: usize, side: CellSide) -> BorderLine {
    looking(page, |look| look.border_at(CellPlace { row, column }, side))
}

fn shading(page: &Page, row: usize, column: usize) -> String {
    let table = first_table(&page.document);
    let cell = table.owner(CellPlace { row, column }).unwrap();
    let color = looking(page, |look| look.shading_of(cell));
    color
        .map(|color| color.text().into_owned())
        .unwrap_or_default()
}

fn is_bold(page: &Page, row: usize, column: usize) -> bool {
    let place = CellPlace { row, column };
    looking(page, |look| look.emphasis_at(place)).contains(Look::BOLD)
}

fn line(style: LineStyle, width: f64) -> BorderLine {
    BorderLine {
        style,
        width,
        color: None,
    }
}

fn with_border(page: &Page, block: usize, side: CellSide, line: BorderLine) -> Page {
    let name = side.border_attribute();
    with_attribute(page, cell_of(page, block), name, json!(line.text()))
}

#[test]
fn borders_shading_and_padding_are_stored_as_text_and_read_back() {
    let dashed = BorderLine {
        style: LineStyle::Dashed,
        width: 1.5,
        color: Some(Rgb {
            red: 1,
            green: 171,
            blue: 255,
        }),
    };
    assert_eq!(dashed.text(), "dashed 1.50 #01abff");
    assert_eq!(BorderLine::from_text(&dashed.text()), Some(dashed));
    assert_eq!(BorderLine::from_text("none"), Some(BorderLine::NONE));
    assert_eq!(BorderLine::NONE.text(), "none");
    for hairline in ["solid", "solid 0.00", "solid -4 #zz0000", "solid nan"] {
        assert_eq!(BorderLine::from_text(hairline), Some(BorderLine::HAIRLINE));
    }
    assert_eq!(BorderLine::from_text("wavy 1"), None);
    let wide = BorderLine::from_text("solid 900").unwrap();
    assert_eq!(wide.width, MAX_BORDER_WIDTH);
    let padding = CellPadding {
        top: 1.0,
        right: 2.5,
        bottom: 3.0,
        left: 0.0,
    };
    assert_eq!(CellPadding::from_text(&padding.text()), Some(padding));
    for unusable in ["", "1 2 3", "1 2 3 4 5", "1 2 nan 4", "1 2 -3 4"] {
        assert_eq!(CellPadding::from_text(unusable), None);
    }
    let blue = Shading::Color(ColorChoice::Named(NamedColor::Blue));
    for shading in [blue, Shading::None] {
        assert_eq!(Shading::from_text(&shading.text()), Some(shading));
    }
    assert_eq!(Shading::from_text("mauve"), None);
}

#[test]
fn a_border_belongs_to_both_cells_it_separates() {
    let thick = line(LineStyle::Solid, 3.0);
    let page = with_border(&three_by_three(), 5, CellSide::Left, thick);
    assert_eq!(border(&page, 1, 1, CellSide::Left), thick);
    assert_eq!(border(&page, 1, 0, CellSide::Right), thick);
    assert_eq!(border(&page, 1, 1, CellSide::Right), BorderLine::HAIRLINE);
    let page = with_border(&page, 2, CellSide::Bottom, thick);
    assert_eq!(border(&page, 1, 1, CellSide::Top), thick);
}

#[test]
fn the_stronger_of_two_borders_wins_and_the_later_one_among_equals() {
    let between = |left: BorderLine, right: BorderLine| {
        let page = with_border(&three_by_three(), 4, CellSide::Right, left);
        let page = with_border(&page, 5, CellSide::Left, right);
        let seen = border(&page, 1, 0, CellSide::Right);
        assert_eq!(border(&page, 1, 1, CellSide::Left), seen);
        seen
    };
    let (thin, thick) = (line(LineStyle::Solid, 1.0), line(LineStyle::Dotted, 2.0));
    assert_eq!(between(thin, thick), thick);
    assert_eq!(between(thick, thin), thick);
    assert_eq!(
        between(BorderLine::HAIRLINE, BorderLine::NONE),
        BorderLine::HAIRLINE
    );
    let dashed = line(LineStyle::Dashed, 1.0);
    assert_eq!(between(thin, dashed), dashed);
    assert_eq!(between(dashed, thin), thin);
    let page = with_border(&three_by_three(), 4, CellSide::Right, BorderLine::NONE);
    assert_eq!(border(&page, 1, 1, CellSide::Left), BorderLine::NONE);
}

#[test]
fn a_border_preset_decides_where_the_cells_say_nothing() {
    let drawn = |preset: &str| {
        let page = three_by_three();
        let table = first_table(&page.document).id();
        let page = with_attribute(&page, table, attribute::TABLE_BORDERS, json!(preset));
        [
            (0, 1, CellSide::Top),
            (1, 0, CellSide::Left),
            (1, 1, CellSide::Top),
            (1, 1, CellSide::Left),
        ]
        .map(|(row, column, side)| border(&page, row, column, side).is_drawn())
    };
    assert_eq!(drawn("outer"), [true, true, false, false]);
    assert_eq!(drawn("horizontal"), [true, false, true, false]);
    assert_eq!(drawn("none"), [false; 4]);
    assert_eq!(drawn("all"), [true; 4]);
    assert_eq!(drawn(""), [true; 4]);
}

#[test]
fn a_table_without_a_style_looks_like_a_plain_grid() {
    let page = three_by_three();
    assert_eq!(border(&page, 0, 0, CellSide::Top), BorderLine::HAIRLINE);
    assert_eq!(border(&page, 0, 0, CellSide::Right), BorderLine::HAIRLINE);
    assert_eq!(shading(&page, 0, 0), "");
    let headed = with_attribute(&page, row_of(&page, 0), attribute::HEADER, json!("true"));
    assert_eq!(shading(&headed, 0, 0), "grey");
    assert_eq!(shading(&headed, 1, 0), "");
}

#[test]
fn a_style_gives_the_header_stripes_and_total_row_their_looks() {
    let page = styled("blue-stripes", "rows total");
    let column: Vec<String> = (0..ROWS).map(|row| shading(&page, row, 2)).collect();
    assert_eq!(column, ["#1f5fbf", "blue", "", "blue", "", ""]);
    let bold: Vec<bool> = (0..ROWS).map(|row| is_bold(&page, row, 0)).collect();
    assert_eq!(bold, [true, false, false, false, false, true]);
    assert_eq!(border(&page, 4, 1, CellSide::Bottom).width, 1.5);
    assert_eq!(border(&page, 5, 1, CellSide::Top).width, 1.5);
    assert!(!border(&page, 1, 1, CellSide::Right).is_drawn());
}

#[test]
fn the_first_and_last_column_stand_out_and_stripes_leave_them_alone() {
    let page = styled("red-header", "first last columns");
    let bold = [0, 1, 2, 3].map(|column| is_bold(&page, 2, column));
    assert_eq!(bold, [true, false, false, true]);
    let row = [0, 1, 2, 3].map(|column| shading(&page, 2, column));
    assert_eq!(row, ["", "red", "", ""]);
    assert_eq!(shading(&page, 0, 1), "#c00000");
    let page = styled("blue-stripes", "first last rows");
    let row = [0, 1, 2, 3].map(|column| shading(&page, 1, column));
    assert_eq!(row, ["blue"; 4]);
}

#[test]
fn own_shading_wins_over_the_style_and_can_hide_it() {
    let page = styled("blue-header", "");
    let own =
        |value: &str| with_attribute(&page, cell_of(&page, 2), attribute::SHADING, json!(value));
    assert_eq!(shading(&own("yellow"), 0, 1), "yellow");
    assert_eq!(shading(&own("none"), 0, 1), "");
    assert_eq!(shading(&own("mauve"), 0, 1), "#1f5fbf");
}

#[test]
fn grey_styles_take_their_line_colour_from_the_theme() {
    for key in ["grey-header", "grey-stripes", "grey-lines", "grey-grid"] {
        assert_eq!(border(&styled(key, ""), 0, 0, CellSide::Top).color, None);
    }
}

#[test]
fn tables_of_one_cell_can_show_every_part_of_every_style() {
    let page = between_paragraphs(table_of(&[&["only"]]));
    let table = first_table(&page.document).id();
    let every = TablePart::ALL.map(TablePart::name).join(" ");
    let page = with_attribute(&page, table, attribute::SHOWN_PARTS, json!(every));
    for style in built_in_table_styles() {
        let page = with_attribute(&page, table, attribute::TABLE_STYLE, json!(style.key));
        let headed = with_attribute(&page, row_of(&page, 0), attribute::HEADER, json!("true"));
        for page in [&page, &headed] {
            shading(page, 0, 0);
            is_bold(page, 0, 0);
            for side in CellSide::ALL {
                border(page, 0, 0, side);
            }
        }
    }
}

#[test]
fn shown_parts_are_stored_as_names() {
    let parts = ShownParts {
        total_row: true,
        striped_columns: true,
        ..ShownParts::default()
    };
    assert_eq!(parts.text(), "columns total");
    assert_eq!(ShownParts::from_text(&parts.text()), parts);
    let read = ShownParts::from_text("total unknown  rows");
    assert_eq!(read.text(), "rows total");
}

#[test]
fn cells_have_their_own_padding_or_that_of_the_table() {
    let page = three_by_three();
    let padding =
        |page: &Page, block| looking(page, |look| look.padding_of(cell_of(page, block))).text();
    assert_eq!(padding(&page, 1), CellPadding::default().text());
    let table = first_table(&page.document).id();
    let page = with_attribute(&page, table, attribute::PADDING, json!("2 2 2 2"));
    let page = with_attribute(
        &page,
        cell_of(&page, 2),
        attribute::PADDING,
        json!("1 20 2 10"),
    );
    assert_eq!(padding(&page, 1), "2.00 2.00 2.00 2.00");
    assert_eq!(padding(&page, 2), "1.00 20.00 2.00 10.00");
}

#[test]
fn cells_and_rows_say_how_they_are_laid_out() {
    let page = three_by_three();
    let cell = cell_of(&page, 1);
    let node = |page: &Page, id| page.document.node(id).unwrap().clone();
    assert_eq!(
        node(&page, cell).vertical_alignment(),
        VerticalAlignment::Top
    );
    assert_eq!(node(&page, cell).text_direction(), TextDirection::Across);
    let page = with_attribute(&page, cell, attribute::VERTICAL_ALIGNMENT, json!("bottom"));
    let page = with_attribute(&page, cell, attribute::TEXT_DIRECTION, json!("up"));
    let changed = node(&page, cell);
    assert_eq!(changed.vertical_alignment(), VerticalAlignment::Bottom);
    assert_eq!(changed.text_direction(), TextDirection::Upwards);
    let row = row_of(&page, 0);
    let height = |value: Value| {
        let page = with_attribute(&page, row, attribute::ROW_HEIGHT, value);
        node(&page, row).minimum_row_height()
    };
    assert_eq!(height(json!("40.5")), 40.5);
    assert_eq!(height(json!("nan")), 0.0);
    assert_eq!(height(json!("-5")), 0.0);
    assert_eq!(height(json!("1e300")), MAX_ROW_HEIGHT);
}

#[test]
fn a_narrow_table_stands_where_its_alignment_says() {
    let page = three_by_three();
    let table = first_table(&page.document).id();
    let offset = |name: &str, value: &str, width: f64| {
        let page = with_attribute(&page, table, name, json!(value));
        let node = page.document.node(table).unwrap().clone();
        (node.table_alignment(), node.table_offset(width))
    };
    let align = attribute::TABLE_ALIGNMENT;
    assert_eq!(offset(align, "center", 0.5), (TableAlignment::Center, 0.25));
    assert_eq!(offset(align, "end", 0.5), (TableAlignment::End, 0.5));
    let indent = attribute::TABLE_INDENT;
    assert_eq!(offset(indent, "2500", 0.5), (TableAlignment::Start, 0.25));
    assert_eq!(offset(indent, "9000", 0.5), (TableAlignment::Start, 0.5));
    assert_eq!(offset(indent, "far", 0.5), (TableAlignment::Start, 0.0));
}
