use super::Writer;
use super::look::{Properties, border, double_line, length};
use crate::export::{HAIRLINE_COLOR, HAIRLINE_WIDTH};
use crate::office::chapter::{Chapter, Place};
use crate::office::frames::{BLACK, BOX_PADDING, box_borders, box_shading};
use crate::office::xml::{Attribute, Xml};
use crate::print_colors::SHADING_COLORS;
use odist_core::style::{BorderLine, BoxLook, BoxStyleRef, LineStyle};
use odist_core::{
    AnnotationMark, AnnotationSet, CellPadding, CellPlace, CellSide, Marks, Node, Rgb, Table,
    TableAlignment, TableCell, TableLook, TextDirection, VerticalAlignment, attribute,
};

const SIDES: [(CellSide, &str, &str); 4] = [
    (
        CellSide::Top,
        "fo:border-top",
        "style:border-line-width-top",
    ),
    (
        CellSide::Left,
        "fo:border-left",
        "style:border-line-width-left",
    ),
    (
        CellSide::Bottom,
        "fo:border-bottom",
        "style:border-line-width-bottom",
    ),
    (
        CellSide::Right,
        "fo:border-right",
        "style:border-line-width-right",
    ),
];

struct CellFormat {
    borders: [BorderLine; 4],
    shading: Option<Rgb>,
    padding: CellPadding,
    direction: TextDirection,
    alignment: VerticalAlignment,
}

pub struct Begun {
    page: Option<&'static str>,
    has_page_break: bool,
}

struct Frame {
    width: f64,
    offset: f64,
    alignment: TableAlignment,
    space_below: f64,
}

fn add_border(own: &mut Properties, name: &'static str, widths: &'static str, line: BorderLine) {
    let style = match line.style {
        LineStyle::None => {
            own.add(name, "none");
            return;
        }
        LineStyle::Solid => "solid",
        LineStyle::Dashed => "dashed",
        LineStyle::Dotted => "dotted",
        LineStyle::Double => "double",
    };
    let width = if line.width > 0.0 {
        line.width
    } else {
        HAIRLINE_WIDTH
    };
    let color = line.color.or_else(|| Rgb::from_text(HAIRLINE_COLOR));
    own.add(name, border(width, style, &color.unwrap_or(BLACK).text()));
    if line.style == LineStyle::Double {
        own.add(widths, double_line(width));
    }
}

pub fn with_row_changes(marks: &Marks, changes: [&AnnotationSet; 2]) -> Marks {
    let mut found: Vec<AnnotationMark> = marks.annotations.iter().copied().collect();
    for mark in changes.into_iter().flat_map(|set| set.iter()) {
        if found.iter().all(|known| known.role != mark.role) {
            found.push(*mark);
        }
    }
    Marks {
        annotations: found.into_iter().collect(),
        ..marks.clone()
    }
}

impl Writer<'_, '_> {
    pub fn begin_frame(&mut self) -> Begun {
        Begun {
            page: self.take_first_page(),
            has_page_break: std::mem::take(&mut self.needs_page_break),
        }
    }

    fn table_style(&mut self, begun: &Begun, frame: &Frame) -> String {
        let mut own = Properties::default();
        own.add("style:width", length(frame.width));
        let side = match frame.alignment {
            TableAlignment::Start => {
                own.add("fo:margin-left", length(frame.offset));
                "left"
            }
            TableAlignment::Center => "center",
            TableAlignment::End => "right",
        };
        own.add("table:align", side);
        own.add("fo:margin-top", "0pt");
        own.add("fo:margin-bottom", length(frame.space_below));
        own.add("table:border-model", "collapsing");
        if begun.has_page_break {
            own.add("fo:break-before", "page");
        }
        let first = self.book.setup.first_page_number;
        if begun.page.is_some() && first != 1 {
            own.add("style:page-number", first.to_string());
        }
        let mut look = Xml::default();
        own.write(&mut look, "style:table-properties", &Xml::default());
        let mut attributes: Vec<Attribute> = Vec::new();
        if let Some(page) = &begun.page {
            attributes.push(("style:master-page-name", page));
        }
        self.automatic.name("table", &attributes, &look)
    }

    fn write_columns(&mut self, xml: &mut Xml, columns: &[f64]) {
        for column in columns {
            let mut look = Xml::default();
            look.leaf(
                "style:table-column-properties",
                &[("style:column-width", &length(*column))],
            );
            let style = self.automatic.name("table-column", &[], &look);
            xml.leaf("table:table-column", &[("table:style-name", &style)]);
        }
    }

    fn row_style(&mut self, node: Option<&Node>) -> String {
        let mut own = Properties::default();
        let height = node.map_or(0.0, |node| node.minimum_row_height());
        if height > 0.0 {
            own.add("style:min-row-height", length(height));
        }
        let breaks = node.is_none_or(|node| node.breaks_across_pages());
        own.add("fo:keep-together", if breaks { "auto" } else { "always" });
        let mut look = Xml::default();
        own.write(&mut look, "style:table-row-properties", &Xml::default());
        self.automatic.name("table-row", &[], &look)
    }

    fn cell_style(&mut self, format: &CellFormat) -> String {
        let mut own = Properties::default();
        for ((_, name, widths), line) in SIDES.into_iter().zip(format.borders) {
            add_border(&mut own, name, widths, line);
        }
        let CellPadding {
            top,
            right,
            bottom,
            left,
        } = format.padding;
        own.add("fo:padding-top", length(top));
        own.add("fo:padding-right", length(right));
        own.add("fo:padding-bottom", length(bottom));
        own.add("fo:padding-left", length(left));
        own.add_if(
            "fo:background-color",
            format.shading.map(|color| color.text()),
        );
        match format.alignment {
            VerticalAlignment::Top => {}
            VerticalAlignment::Middle => own.add("style:vertical-align", "middle"),
            VerticalAlignment::Bottom => own.add("style:vertical-align", "bottom"),
        }
        match format.direction {
            TextDirection::Across => {}
            TextDirection::Upwards => own.add("loext:writing-mode", "bt-lr"),
            TextDirection::Downwards => own.add("style:writing-mode", "tb-rl"),
        }
        let mut look = Xml::default();
        own.write(&mut look, "style:table-cell-properties", &Xml::default());
        self.automatic.name("table-cell", &[], &look)
    }

    pub fn table(
        &mut self,
        xml: &mut Xml,
        chapter: &Chapter,
        table: &Table,
        place: &Place,
        space_below: f64,
    ) {
        let document = chapter.document;
        let Some(node) = document.node(table.id()) else {
            return;
        };
        let begun = self.begin_frame();
        let look = document.table_look(table, chapter.content.sheet.resolved().tables());
        let shares = document.column_shares(table);
        let total: f64 = shares.iter().sum();
        let columns: Vec<f64> = shares.iter().map(|share| share * place.width).collect();
        let frame = Frame {
            width: total * place.width,
            offset: node.table_offset(total) * place.width,
            alignment: node.table_alignment(),
            space_below,
        };
        let style = self.table_style(&begun, &frame);
        let name = format!("Table{}", self.next_id());
        let names: [Attribute; 2] = [("table:name", &name), ("table:style-name", &style)];
        xml.within("table:table", &names, |xml| {
            self.write_columns(xml, &columns);
            let headers = look.header_row_count().min(table.row_count());
            if headers > 0 {
                xml.within("table:table-header-rows", &[], |xml| {
                    for row in 0..headers {
                        self.row(xml, chapter, (table, node, &look), row, (&columns, place));
                    }
                });
            }
            for row in headers..table.row_count() {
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
        let style = self.row_style(node.map(|node| &**node));
        let none = AnnotationSet::default();
        let own = node.map_or(&none, |node| &node.annotations);
        let place = Place {
            boxed: with_row_changes(&place.boxed, [own, &table_node.annotations]),
            ..place.clone()
        };
        xml.within("table:table-row", &[("table:style-name", &style)], |xml| {
            for column in 0..table.column_count() {
                let Some(cell) = table.owner(CellPlace { row, column }) else {
                    xml.within("table:table-cell", &[], |xml| xml.leaf("text:p", &[]));
                    continue;
                };
                if cell.place == (CellPlace { row, column }) {
                    self.cell(xml, chapter, look, cell, (columns, &place));
                } else {
                    xml.leaf("table:covered-table-cell", &[]);
                }
            }
        });
    }

    fn cell(
        &mut self,
        xml: &mut Xml,
        chapter: &Chapter,
        look: &TableLook,
        cell: &TableCell,
        (columns, place): (&[f64], &Place),
    ) {
        let Some(node) = chapter.document.node(cell.id) else {
            xml.within("table:table-cell", &[], |xml| xml.leaf("text:p", &[]));
            return;
        };
        let covered = columns.get(cell.place.column..cell.end_column());
        let width: f64 = covered.unwrap_or_default().iter().sum();
        let borders = SIDES.map(|(side, _, _)| {
            let place = CellPlace {
                row: if side == CellSide::Bottom {
                    cell.end_row() - 1
                } else {
                    cell.place.row
                },
                column: if side == CellSide::Right {
                    cell.end_column() - 1
                } else {
                    cell.place.column
                },
            };
            look.border_at(place, side)
        });
        let padding = look.padding_of(cell.id);
        let format = CellFormat {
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
        let style = self.cell_style(&format);
        let mut attributes: Vec<Attribute> = vec![
            ("table:style-name", &style),
            ("office:value-type", &"string"),
        ];
        if cell.column_span > 1 {
            attributes.push(("table:number-columns-spanned", &cell.column_span));
        }
        if cell.row_span > 1 {
            attributes.push(("table:number-rows-spanned", &cell.row_span));
        }
        xml.within("table:table-cell", &attributes, |xml| {
            self.children(xml, chapter, node, &inside);
        });
    }

    pub fn boxed(
        &mut self,
        xml: &mut Xml,
        node: &Node,
        look: &BoxLook,
        (width, space_below): (f64, f64),
        (content, begun): (&Xml, Begun),
    ) {
        let kind = node.attributes.get(attribute::CALLOUT_KIND);
        let kind = kind.and_then(|kind| BoxStyleRef::from_name(kind.as_str()?));
        let kind = kind.unwrap_or(BoxStyleRef::Note);
        let name = self.names.boxed(kind).map(|id| self.names.shown_name(id));
        let name = name.unwrap_or("Box").to_owned();
        let name = format!("{name} {}", self.next_id());
        let frame = Frame {
            width,
            offset: 0.0,
            alignment: TableAlignment::Start,
            space_below,
        };
        let style = self.table_style(&begun, &frame);
        let format = CellFormat {
            borders: box_borders(look),
            shading: box_shading(node, look),
            padding: BOX_PADDING,
            direction: TextDirection::Across,
            alignment: VerticalAlignment::Top,
        };
        let row = self.row_style(None);
        let cell = self.cell_style(&format);
        let names: [Attribute; 2] = [("table:name", &name), ("table:style-name", &style)];
        xml.within("table:table", &names, |xml| {
            self.write_columns(xml, &[width]);
            xml.within("table:table-row", &[("table:style-name", &row)], |xml| {
                let attributes: [Attribute; 2] = [
                    ("table:style-name", &cell),
                    ("office:value-type", &"string"),
                ];
                xml.within("table:table-cell", &attributes, |xml| xml.add(content));
            });
        });
    }
}
