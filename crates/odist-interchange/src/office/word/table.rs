use super::look::{hex, twentieths};
use super::{Chapter, Place, Word};
use crate::export::{HAIRLINE_COLOR, HAIRLINE_WIDTH};
use crate::office::xml::Xml;
use crate::print_colors::{SHADING_COLORS, TEXT_COLORS, printed_background};
use odist_core::style::{BorderLine, BoxEdge, BoxLook, BoxStyleRef, LineStyle};
use odist_core::{
    CellPadding, CellPlace, CellSide, ColorChoice, Node, Rgb, Table, TableAlignment, TableCell,
    TableLook, TextDirection, VerticalAlignment, attribute,
};

const EIGHTHS: f64 = 8.0;
const THINNEST: i64 = 2;
const THICKEST: i64 = 96;
const THICK_EDGE: f64 = 3.0;
const THIN_EDGE: f64 = 1.0;
const BOX_PADDING: CellPadding = CellPadding {
    top: 8.0,
    right: 12.0,
    bottom: 8.0,
    left: 12.0,
};
const BLACK: Rgb = Rgb {
    red: 0,
    green: 0,
    blue: 0,
};
const SIDES: [(CellSide, &str); 4] = [
    (CellSide::Top, "w:top"),
    (CellSide::Left, "w:left"),
    (CellSide::Bottom, "w:bottom"),
    (CellSide::Right, "w:right"),
];

pub fn inside_box(width: f64) -> f64 {
    (width - BOX_PADDING.left - BOX_PADDING.right).max(1.0)
}

struct CellFormat {
    width: f64,
    span: usize,
    is_merged: Option<bool>,
    borders: [BorderLine; 4],
    shading: Option<Rgb>,
    padding: CellPadding,
    direction: TextDirection,
    alignment: VerticalAlignment,
}

impl CellFormat {
    fn write(&self, xml: &mut Xml) {
        xml.within("w:tcPr", &[], |xml| {
            let width = twentieths(self.width).max(1);
            xml.leaf("w:tcW", &[("w:w", &width), ("w:type", &"dxa")]);
            if self.span > 1 {
                xml.leaf("w:gridSpan", &[("w:val", &self.span)]);
            }
            match self.is_merged {
                Some(true) => xml.leaf("w:vMerge", &[("w:val", &"restart")]),
                Some(false) => xml.leaf("w:vMerge", &[]),
                None => {}
            }
            xml.within("w:tcBorders", &[], |xml| {
                for ((_, tag), line) in SIDES.iter().zip(self.borders) {
                    write_border(xml, tag, line);
                }
            });
            if let Some(color) = self.shading {
                xml.leaf(
                    "w:shd",
                    &[
                        ("w:val", &"clear"),
                        ("w:color", &"auto"),
                        ("w:fill", &hex(color)),
                    ],
                );
            }
            xml.within("w:tcMar", &[], |xml| {
                let CellPadding {
                    top,
                    right,
                    bottom,
                    left,
                } = self.padding;
                for ((_, tag), side) in SIDES.iter().zip([top, left, bottom, right]) {
                    xml.leaf(tag, &[("w:w", &twentieths(side)), ("w:type", &"dxa")]);
                }
            });
            match self.direction {
                TextDirection::Across => {}
                TextDirection::Upwards => xml.leaf("w:textDirection", &[("w:val", &"btLr")]),
                TextDirection::Downwards => xml.leaf("w:textDirection", &[("w:val", &"tbRl")]),
            }
            match self.alignment {
                VerticalAlignment::Top => {}
                VerticalAlignment::Middle => xml.leaf("w:vAlign", &[("w:val", &"center")]),
                VerticalAlignment::Bottom => xml.leaf("w:vAlign", &[("w:val", &"bottom")]),
            }
        });
    }
}

fn write_border(xml: &mut Xml, tag: &str, line: BorderLine) {
    let name = match line.style {
        LineStyle::None => {
            xml.leaf(tag, &[("w:val", &"nil")]);
            return;
        }
        LineStyle::Solid => "single",
        LineStyle::Dashed => "dashed",
        LineStyle::Dotted => "dotted",
        LineStyle::Double => "double",
    };
    let width = if line.width > 0.0 {
        line.width
    } else {
        HAIRLINE_WIDTH
    };
    let size = ((width * EIGHTHS).round() as i64).clamp(THINNEST, THICKEST);
    let color = line.color.or_else(|| Rgb::from_text(HAIRLINE_COLOR));
    xml.leaf(
        tag,
        &[
            ("w:val", &name),
            ("w:sz", &size),
            ("w:space", &0),
            ("w:color", &hex(color.unwrap_or(BLACK))),
        ],
    );
}

fn write_table_start(
    xml: &mut Xml,
    style: Option<&str>,
    width: f64,
    (alignment, offset): (TableAlignment, f64),
    columns: &[f64],
) {
    xml.within("w:tblPr", &[], |xml| {
        if let Some(style) = style {
            xml.leaf("w:tblStyle", &[("w:val", &style)]);
        }
        let width = twentieths(width).max(1);
        xml.leaf("w:tblW", &[("w:w", &width), ("w:type", &"dxa")]);
        match alignment {
            TableAlignment::Start => {
                let offset = twentieths(offset);
                xml.leaf("w:tblInd", &[("w:w", &offset), ("w:type", &"dxa")]);
            }
            TableAlignment::Center => xml.leaf("w:jc", &[("w:val", &"center")]),
            TableAlignment::End => xml.leaf("w:jc", &[("w:val", &"right")]),
        }
        xml.leaf("w:tblLayout", &[("w:type", &"fixed")]);
    });
    xml.within("w:tblGrid", &[], |xml| {
        for column in columns {
            let width = twentieths(*column).max(1);
            xml.leaf("w:gridCol", &[("w:w", &width)]);
        }
    });
}

impl Word<'_, '_> {
    pub fn table(&mut self, xml: &mut Xml, chapter: &Chapter, table: &Table, place: &Place) {
        let document = chapter.document;
        let Some(node) = document.node(table.id()) else {
            return;
        };
        let look = document.table_look(table, chapter.content.sheet.resolved().tables());
        let shares = document.column_shares(table);
        let total: f64 = shares.iter().sum();
        let columns: Vec<f64> = shares.iter().map(|share| share * place.width).collect();
        let position = (
            node.table_alignment(),
            node.table_offset(total) * place.width,
        );
        xml.within("w:tbl", &[], |xml| {
            write_table_start(xml, None, total * place.width, position, &columns);
            for row in 0..table.row_count() {
                self.row(xml, chapter, (table, node, &look), row, (&columns, place));
            }
        });
    }

    fn row(
        &mut self,
        xml: &mut Xml,
        chapter: &Chapter,
        (table, table_node, look): (&Table, &Node, &TableLook),
        row: usize,
        (columns, place): (&[f64], &Place),
    ) {
        let node = table.row_id(row).and_then(|id| chapter.document.node(id));
        xml.within("w:tr", &[], |xml| {
            xml.within_if_any("w:trPr", |xml| {
                if node.is_some_and(|node| !node.breaks_across_pages()) {
                    xml.leaf("w:cantSplit", &[]);
                }
                let height = node.map_or(0.0, |node| node.minimum_row_height());
                if height > 0.0 {
                    let height = twentieths(height);
                    xml.leaf("w:trHeight", &[("w:val", &height), ("w:hRule", &"atLeast")]);
                }
                if row < look.header_row_count() {
                    xml.leaf("w:tblHeader", &[]);
                }
                if let Some(node) = node {
                    let marks = [&node.annotations, &table_node.annotations];
                    self.row_change(xml, chapter, marks);
                }
            });
            let mut column = 0;
            while column < table.column_count() {
                let Some(cell) = table.owner(CellPlace { row, column }) else {
                    xml.within("w:tc", &[], |xml| xml.leaf("w:p", &[]));
                    column += 1;
                    continue;
                };
                self.cell(xml, chapter, look, (cell, row), (columns, place));
                column = cell.end_column().max(column + 1);
            }
        });
    }

    fn cell(
        &mut self,
        xml: &mut Xml,
        chapter: &Chapter,
        look: &TableLook,
        (cell, row): (&TableCell, usize),
        (columns, place): (&[f64], &Place),
    ) {
        let Some(node) = chapter.document.node(cell.id) else {
            xml.within("w:tc", &[], |xml| xml.leaf("w:p", &[]));
            return;
        };
        let covered = columns.get(cell.place.column..cell.end_column());
        let width: f64 = covered.unwrap_or_default().iter().sum();
        let borders = SIDES.map(|(side, _)| {
            let is_inside = match side {
                CellSide::Top => row > cell.place.row,
                CellSide::Bottom => row + 1 < cell.end_row(),
                CellSide::Left | CellSide::Right => false,
            };
            let column = if side == CellSide::Right {
                cell.end_column() - 1
            } else {
                cell.place.column
            };
            if is_inside {
                BorderLine::NONE
            } else {
                look.border_at(CellPlace { row, column }, side)
            }
        });
        let is_start = row == cell.place.row;
        let padding = look.padding_of(cell.id);
        let format = CellFormat {
            width,
            span: cell.column_span,
            is_merged: (cell.row_span > 1).then_some(is_start),
            borders,
            shading: look
                .shading_of(cell)
                .map(|color| SHADING_COLORS.printed(color)),
            padding,
            direction: node.text_direction(),
            alignment: node.vertical_alignment(),
        };
        let mut boxed = place.boxed.clone();
        boxed.look |= look.emphasis_at(cell.place);
        let inside = Place {
            width: (width - padding.left - padding.right).max(1.0),
            boxed,
            is_framed: true,
            ..place.clone()
        };
        xml.within("w:tc", &[], |xml| {
            format.write(xml);
            if is_start {
                self.children(xml, chapter, node, &inside);
            } else {
                xml.leaf("w:p", &[]);
            }
        });
    }

    pub fn boxed(
        &mut self,
        xml: &mut Xml,
        chapter: &Chapter,
        node: &Node,
        (look, width): (&BoxLook, f64),
        content: &Xml,
    ) {
        let named = |name| node.attributes.get(name).and_then(|value| value.as_str());
        let kind = named(attribute::CALLOUT_KIND).and_then(BoxStyleRef::from_name);
        let style = kind.or((!node.is_unknown()).then_some(BoxStyleRef::Note));
        let style = style.and_then(|style| self.names.boxed(style));
        let is_own_color = named(attribute::CALLOUT_COLOR)
            .and_then(ColorChoice::from_text)
            .is_some();
        let line = |width| BorderLine {
            style: LineStyle::Solid,
            width,
            color: Some(
                look.edge_color
                    .map_or(BLACK, |color| TEXT_COLORS.printed(color)),
            ),
        };
        let (thick, none) = (line(THICK_EDGE), BorderLine::NONE);
        let borders = match look.edge {
            BoxEdge::None => [none; 4],
            BoxEdge::Start => [none, thick, none, none],
            BoxEdge::Sides => [none, thick, none, thick],
            BoxEdge::Box => [line(THIN_EDGE); 4],
        };
        let format = CellFormat {
            width,
            span: 1,
            is_merged: None,
            borders,
            shading: look
                .background
                .map(|color| printed_background(color, is_own_color)),
            padding: BOX_PADDING,
            direction: TextDirection::Across,
            alignment: VerticalAlignment::Top,
        };
        let style = style.map(str::to_owned);
        xml.within("w:tbl", &[], |xml| {
            let position = (TableAlignment::Start, 0.0);
            write_table_start(xml, style.as_deref(), width, position, &[width]);
            xml.within("w:tr", &[], |xml| {
                xml.within_if_any("w:trPr", |xml| {
                    let marks = &node.annotations;
                    self.row_change(xml, chapter, [marks, marks]);
                });
                xml.within("w:tc", &[], |xml| {
                    format.write(xml);
                    xml.add(content);
                });
            });
        });
    }
}
