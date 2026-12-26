use super::toolbar::shown_color;
use gpui::{Bounds, Pixels, Window, fill, point, px, size};
use scribe_core::edit;
use scribe_core::style::{BorderLine, TableStyles};
use scribe_core::{
    CellPlace, CellSide, ColorChoice, Document, DocumentParts, Id, Look, Node, Position, Rgb,
    Selection, Text, Transaction,
};
use scribe_layout::Palette;

const ROWS: usize = 5;
const COLUMNS: usize = 4;
const THICK_FROM: f64 = 1.5;
const TEXT_SHARE: f32 = 0.55;
const TEXT_OPACITY: f32 = 0.55;
const HAIRLINE_OPACITY: f32 = 0.6;
const TEXT_INSET: f32 = 3.0;

#[derive(Clone, Debug, PartialEq)]
struct SampleCell {
    place: CellPlace,
    shading: Option<ColorChoice>,
    is_bold: bool,
    lines: [BorderLine; 4],
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TableSample(Vec<SampleCell>);

fn blank_table() -> Option<(Document, Selection)> {
    let paragraph = Node::paragraph(Text::plain(""));
    let start = Selection::at(Position::new(paragraph.id, 0));
    let parts = DocumentParts::in_order(Id::generate(), vec![paragraph]);
    let document = Document::from_parts(parts).ok()?;
    let document = after(
        &document,
        &edit::insert_table(&document, start, ROWS, COLUMNS),
    )?;
    let first = document
        .blocks()
        .find(|block| document.table_at(block.id).is_some())?;
    let place = Selection::at(Position::new(first.id, 0));
    if edit::has_header_row(&document, place) {
        return Some((document, place));
    }
    let headed = after(&document, &edit::toggle_header_rows(&document, place))?;
    Some((headed, place))
}

fn after(document: &Document, transaction: &Transaction) -> Option<Document> {
    document.apply(transaction).ok()
}

pub fn samples_of(keys: &[String], styles: &TableStyles) -> Vec<TableSample> {
    let blank = blank_table();
    let sample = |key: &String| {
        let (document, place) = blank.as_ref()?;
        TableSample::of(document, *place, key, styles)
    };
    keys.iter()
        .map(|key| sample(key).unwrap_or_default())
        .collect()
}

impl TableSample {
    fn of(blank: &Document, place: Selection, key: &str, styles: &TableStyles) -> Option<Self> {
        let document = after(blank, &edit::apply_table_style(blank, place, key, styles))?;
        let table = document.table_around(place)?;
        let look = document.table_look(&table, styles);
        let cells = table.cells().iter().map(|cell| SampleCell {
            place: cell.place,
            shading: look.shading_of(cell),
            is_bold: look.emphasis_at(cell.place).contains(Look::BOLD),
            lines: CellSide::ALL.map(|side| look.border_at(cell.place, side)),
        });
        Some(Self(cells.collect()))
    }

    pub fn paint(&self, area: Bounds<Pixels>, palette: &Palette, window: &mut Window) {
        window.paint_quad(fill(area, shown_color(palette.page)));
        for cell in &self.0 {
            let place = area_of(cell.place, area);
            if let Some(shading) = cell.shading {
                window.paint_quad(fill(place, shown_color(palette.shading(shading))));
            }
            let opacity = if cell.is_bold { 1.0 } else { TEXT_OPACITY };
            let text = shown_color(palette.text_on(cell.shading)).opacity(opacity);
            window.paint_quad(fill(line_of_text(cell, place), text));
        }
        for cell in &self.0 {
            for (side, line) in CellSide::ALL.into_iter().zip(cell.lines) {
                if line.is_drawn() && !is_drawn_by_neighbour(cell.place, side) {
                    let opacity = if line.width > 0.0 {
                        1.0
                    } else {
                        HAIRLINE_OPACITY
                    };
                    let color = line.color.map_or(palette.text, |color: Rgb| {
                        palette.shading(ColorChoice::Exact(color))
                    });
                    let place = area_of(cell.place, area);
                    let place = edge_of(place, side, thickness(line), area);
                    window.paint_quad(fill(place, shown_color(color).opacity(opacity)));
                }
            }
        }
    }
}

fn is_drawn_by_neighbour(place: CellPlace, side: CellSide) -> bool {
    match side {
        CellSide::Top => place.row > 0,
        CellSide::Left => place.column > 0,
        CellSide::Right | CellSide::Bottom => false,
    }
}

fn thickness(line: BorderLine) -> Pixels {
    px(if line.width >= THICK_FROM { 2.0 } else { 1.0 })
}

fn area_of(place: CellPlace, area: Bounds<Pixels>) -> Bounds<Pixels> {
    let edge = |whole: Pixels, index: usize, count: usize| {
        let share = index as f32 / count as f32;
        ((whole - px(1.0)) * share).round()
    };
    let corner = |row, column| {
        let across = edge(area.size.width, column, COLUMNS);
        let down = edge(area.size.height, row, ROWS);
        area.origin + point(across, down)
    };
    let start = corner(place.row, place.column);
    Bounds::from_corners(start, corner(place.row + 1, place.column + 1))
}

fn line_of_text(cell: &SampleCell, place: Bounds<Pixels>) -> Bounds<Pixels> {
    let height = if cell.is_bold { 2.0 } else { 1.0 };
    let width = ((place.size.width - px(TEXT_INSET + 1.0)) * TEXT_SHARE).round();
    let start = point(place.left() + px(TEXT_INSET), place.center().y.floor());
    Bounds::new(start, size(width, px(height)))
}

fn edge_of(
    cell: Bounds<Pixels>,
    side: CellSide,
    thickness: Pixels,
    area: Bounds<Pixels>,
) -> Bounds<Pixels> {
    let last = area.bottom_right() - point(thickness, thickness);
    let start = match side {
        CellSide::Top | CellSide::Left => cell.origin,
        CellSide::Bottom => point(cell.left(), cell.bottom().min(last.y)),
        CellSide::Right => point(cell.right().min(last.x), cell.top()),
    };
    let length = if side.is_horizontal() {
        size(cell.size.width + px(1.0), thickness)
    } else {
        size(thickness, cell.size.height + px(1.0))
    };
    Bounds::new(start, length)
}

#[cfg(test)]
mod tests {
    use super::*;
    use scribe_core::style::built_in_table_styles;

    #[test]
    fn every_ready_made_style_has_a_sample_of_its_own() {
        let styles = built_in_table_styles().iter();
        let keys: Vec<String> = styles.map(|style| style.key.clone()).collect();
        let samples = samples_of(&keys, &TableStyles::default());
        for (index, sample) in samples.iter().enumerate() {
            assert_eq!(sample.0.len(), ROWS * COLUMNS);
            assert!(!samples[..index].contains(sample), "{}", keys[index]);
        }
    }

    #[test]
    fn the_edges_of_a_sample_stay_inside_its_area() {
        let area = Bounds::new(point(px(10.0), px(20.0)), size(px(41.0), px(32.0)));
        for row in 0..ROWS {
            for column in 0..COLUMNS {
                let cell = area_of(CellPlace { row, column }, area);
                for side in CellSide::ALL {
                    let edge = edge_of(cell, side, px(2.0), area);
                    assert_eq!(edge.union(&area), area, "{row} {column} {side:?}");
                }
            }
        }
    }
}
