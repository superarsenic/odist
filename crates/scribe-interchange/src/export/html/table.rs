use super::Source;
use crate::print_colors::SHADING_COLORS;
use scribe_core::style::BorderLine;
use scribe_core::{
    CellPlace, CellSide, Look, Node, Table, TableAlignment, TableCell, TableLook, TextDirection,
    VerticalAlignment,
};
use std::fmt::Write as _;

pub const HAIRLINE_WIDTH: f64 = 0.75;
const HEADER_STYLE: &str = "text-align:start;";
pub const HAIRLINE_COLOR: &str = "#808080";

impl Source<'_> {
    pub(super) fn table(&self, table: &Table) -> String {
        let document = self.content.document;
        let Some(node) = document.node(table.id()) else {
            return String::new();
        };
        let look = document.table_look(table, self.content.sheet.resolved().tables());
        let shares = document.column_shares(table);
        let total: f64 = shares.iter().sum();
        let mut out = format!(
            "<table style=\"{}border-collapse:collapse;width:{:.1}%{}\">\n<colgroup>",
            self.break_style(node),
            total * 100.0,
            position_style(node, total)
        );
        for share in shares {
            let _ = write!(out, "<col style=\"width:{:.2}%\">", share / total * 100.0);
        }
        out += "</colgroup>\n";
        let headers = look.header_row_count();
        out += if headers > 0 {
            "<thead>\n"
        } else {
            "<tbody>\n"
        };
        for row in 0..table.row_count() {
            if row > 0 && row == headers {
                out += "</thead>\n<tbody>\n";
            }
            self.add_row(&mut out, table, &look, row);
        }
        out += if headers == table.row_count() {
            "</thead>\n</table>\n"
        } else {
            "</tbody>\n</table>\n"
        };
        out
    }

    fn add_row(&self, out: &mut String, table: &Table, look: &TableLook<'_>, row: usize) {
        let document = self.content.document;
        let node = table.row_id(row).and_then(|id| document.node(id));
        let height = node.map_or(0.0, |node| node.minimum_row_height());
        if height > 0.0 {
            let _ = writeln!(out, "<tr style=\"height:{height:.1}pt\">");
        } else {
            out.push_str("<tr>\n");
        }
        let is_header = row < look.header_row_count();
        let (opening, tag) = if is_header {
            ("th scope=\"col\"", "th")
        } else {
            ("td", "td")
        };
        for cell in table.cells_of_row(row) {
            if let Some(node) = document.node(cell.id) {
                let _ = writeln!(
                    out,
                    "<{opening}{}{} style=\"{}{}\">{}</{tag}>",
                    span("rowspan", cell.row_span),
                    span("colspan", cell.column_span),
                    if is_header { HEADER_STYLE } else { "" },
                    cell_style(look, cell, node, is_header),
                    self.children_of(node)
                );
            }
        }
        out.push_str("</tr>\n");
    }
}

fn span(name: &str, span: usize) -> String {
    if span > 1 {
        format!(" {name}=\"{span}\"")
    } else {
        String::new()
    }
}

fn position_style(node: &Node, width: f64) -> String {
    match node.table_alignment() {
        TableAlignment::Center => ";margin-left:auto;margin-right:auto".to_owned(),
        TableAlignment::End => ";margin-left:auto;margin-right:0".to_owned(),
        TableAlignment::Start => {
            let offset = node.table_offset(width);
            if offset > 0.0 {
                format!(";margin-left:{:.1}%", offset * 100.0)
            } else {
                String::new()
            }
        }
    }
}

fn cell_style(look: &TableLook<'_>, cell: &TableCell, node: &Node, is_header: bool) -> String {
    let mut style = String::new();
    for side in CellSide::ALL {
        let edge = match side {
            CellSide::Bottom | CellSide::Right => CellPlace {
                row: cell.end_row() - 1,
                column: cell.end_column() - 1,
            },
            CellSide::Top | CellSide::Left => cell.place,
        };
        let line = border_text(look.border_at(edge, side));
        let _ = write!(style, "{}:{line};", side.border_attribute());
    }
    let emphasis = look.emphasis_at(cell.place);
    if emphasis.contains(Look::BOLD) {
        style += "font-weight:bold;";
    } else if is_header {
        style += "font-weight:normal;";
    }
    if emphasis.contains(Look::ITALIC) {
        style += "font-style:italic;";
    }
    if let Some(shading) = look.shading_of(cell) {
        let color = SHADING_COLORS.printed(shading).text();
        let _ = write!(style, "background-color:{color};");
    }
    let padding = look.padding_of(cell.id);
    let vertical = match node.vertical_alignment() {
        VerticalAlignment::Top => "top",
        VerticalAlignment::Middle => "middle",
        VerticalAlignment::Bottom => "bottom",
    };
    let _ = write!(
        style,
        "padding:{:.2}pt {:.2}pt {:.2}pt {:.2}pt;vertical-align:{vertical};",
        padding.top, padding.right, padding.bottom, padding.left
    );
    style
        + match node.text_direction() {
            TextDirection::Across => "",
            TextDirection::Upwards => "writing-mode:sideways-lr;",
            TextDirection::Downwards => "writing-mode:vertical-rl;",
        }
}

fn border_text(line: BorderLine) -> String {
    if !line.is_drawn() {
        return "none".to_owned();
    }
    let width = if line.width > 0.0 {
        line.width
    } else {
        HAIRLINE_WIDTH
    };
    let color = line.color.map(|color| color.text());
    let color = color.as_deref().unwrap_or(HAIRLINE_COLOR);
    format!("{width:.2}pt {} {color}", line.style.name())
}
