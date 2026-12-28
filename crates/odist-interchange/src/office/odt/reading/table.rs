use super::Translator;
use super::looks::{border, hex, length};
use crate::ImportError;
use crate::office::tree::Element;
use odist_core::MAX_TABLE_SPAN;
use std::collections::HashMap;

const MOST_CELLS_IN_ALL: usize = 200_000;
const BOX: &str = "Box ";
const SIDES: [(&str, &str); 4] = [
    ("w:top", "fo:border-top"),
    ("w:left", "fo:border-left"),
    ("w:bottom", "fo:border-bottom"),
    ("w:right", "fo:border-right"),
];
const PADDINGS: [(&str, &str); 4] = [
    ("w:top", "fo:padding-top"),
    ("w:left", "fo:padding-left"),
    ("w:bottom", "fo:padding-bottom"),
    ("w:right", "fo:padding-right"),
];

struct Row<'a> {
    element: &'a Element,
    is_header: bool,
}

struct Reach {
    rows: usize,
    span: usize,
    properties: Element,
}

fn repeated(element: &Element, name: &str) -> usize {
    element.number(name).unwrap_or(1).clamp(1, MAX_TABLE_SPAN)
}

fn collect_rows<'a>(around: &'a Element, is_header: bool, rows: &mut Vec<Row<'a>>) {
    for child in around.elements() {
        match &*child.name {
            "table:table-row" => {
                for _ in 0..repeated(child, "table:number-rows-repeated") {
                    rows.push(Row {
                        element: child,
                        is_header,
                    });
                }
            }
            "table:table-header-rows" => collect_rows(child, true, rows),
            "table:table-rows" | "table:table-row-group" => collect_rows(child, is_header, rows),
            _ => {}
        }
    }
}

fn collect_columns<'a>(around: &'a Element, columns: &mut Vec<&'a Element>) {
    for child in around.elements() {
        match &*child.name {
            "table:table-column" => {
                for _ in 0..repeated(child, "table:number-columns-repeated") {
                    columns.push(child);
                }
            }
            "table:table-columns" | "table:table-header-columns" | "table:table-column-group" => {
                collect_columns(child, columns);
            }
            _ => {}
        }
    }
}

fn box_style(name: &str) -> Option<&str> {
    let kind = name.trim_end_matches(|letter: char| letter.is_ascii_digit());
    let kind = kind.strip_suffix(' ')?;
    (kind.starts_with(BOX) && kind.len() < name.len()).then_some(kind)
}

fn color_of(properties: Option<&Element>) -> Option<&str> {
    let color = properties?.attribute("fo:background-color")?;
    (color != "transparent").then_some(color)
}

impl<'a> Translator<'a> {
    pub fn read_table(&mut self, table: &'a Element) -> Result<(), ImportError> {
        let style = table.attribute("table:style-name");
        let look = self
            .styles
            .property("table", style, "style:table-properties");
        let value = |name| look.and_then(|look| look.attribute(name));
        let starts_page =
            value("fo:break-before") == Some("page") || std::mem::take(&mut self.breaks_page);
        if starts_page && self.depth == 0 {
            let page = Element::named("w:br").with("w:type", "page");
            let run = Element::named("w:r").holding(page);
            self.out.push(Element::named("w:p").holding(run));
        }
        let mut rows = Vec::new();
        collect_rows(table, false, &mut rows);
        let mut columns = Vec::new();
        collect_columns(table, &mut columns);
        self.budget.step()?;
        if rows.len().max(columns.len()) > MOST_CELLS_IN_ALL {
            return Err(ImportError::TooLarge);
        }
        let name = table.attribute("table:name").unwrap_or_default();
        self.add_table_place(name);
        let mut properties = Element::named("w:tblPr");
        if let Some(kind) = box_style(name) {
            properties.add(Element::named("w:tblStyle").with("w:val", kind));
            self.box_styles.insert(kind.to_owned());
        }
        match value("table:align") {
            Some(side @ ("center" | "right")) => {
                properties.add(Element::named("w:jc").with("w:val", side));
            }
            Some("left") => {
                let margin = look.and_then(|look| length(look, &["fo:margin-left"]));
                let indent = margin.map(|margin| Element::named("w:tblInd").with("w:w", margin));
                if let Some(indent) = indent {
                    properties.add(indent);
                }
            }
            _ => {}
        }
        let mut grid = Element::named("w:tblGrid");
        let mut is_measured = true;
        let mut grid_widths = Vec::new();
        for column in columns {
            let style = column.attribute("table:style-name");
            let look = self
                .styles
                .property("table-column", style, "style:table-column-properties");
            let width = look.and_then(|look| length(look, &["style:column-width"]));
            let share = look.and_then(|look| look.attribute("style:rel-column-width"));
            is_measured &= width.is_some();
            if let Some(width) = width {
                let own = Element::named("w:tcW").with("w:type", "dxa");
                grid_widths.push(own.with("w:w", width));
            }
            let width = width.or_else(|| share?.strip_suffix('*'));
            grid.add(Element::named("w:gridCol").with("w:w", width.unwrap_or("1")));
        }
        let share = value("style:rel-width").filter(|share| share.ends_with('%'));
        if let Some(share) = share.or((!is_measured).then_some("100%")) {
            let width = Element::named("w:tblW").with("w:type", "pct");
            properties.add(width.with("w:w", share));
        }
        let mut written = Element::named("w:tbl").holding(properties).holding(grid);
        let mut reaching: HashMap<usize, Reach> = HashMap::new();
        let color = color_of(look);
        let mut widths = grid_widths.into_iter();
        let width = widths.next().filter(|_| widths.next().is_none());
        for row in rows {
            let row = self.read_row(&row, (color, width.as_ref()), &mut reaching)?;
            written.add(row);
        }
        self.out.push(written);
        Ok(())
    }

    fn add_table_place(&mut self, name: &str) {
        if !name.is_empty() {
            let id = self.next_id().to_string();
            let mark = Element::named("w:bookmarkStart").with("w:id", id.clone());
            self.out.push(mark.with("w:name", format!("{name}|table")));
            self.out
                .push(Element::named("w:bookmarkEnd").with("w:id", id));
        }
    }

    fn read_row(
        &mut self,
        row: &Row<'a>,
        (color, width): (Option<&str>, Option<&Element>),
        reaching: &mut HashMap<usize, Reach>,
    ) -> Result<Element, ImportError> {
        self.budget.step()?;
        let style = row.element.attribute("table:style-name");
        let look = self
            .styles
            .property("table-row", style, "style:table-row-properties");
        let color = color_of(look).or(color);
        let mut properties = Element::named("w:trPr");
        if row.is_header {
            properties.add(Element::named("w:tblHeader"));
        }
        if look.and_then(|look| look.attribute("fo:keep-together")) == Some("always") {
            properties.add(Element::named("w:cantSplit"));
        }
        let height = ["style:min-row-height", "style:row-height"];
        if let Some(height) = look.and_then(|look| length(look, &height)) {
            properties.add(Element::named("w:trHeight").with("w:val", height));
        }
        let mut written = Element::named("w:tr").holding(properties);
        let mut column = 0;
        let mut covered_until = 0;
        for cell in row.element.elements() {
            let is_covered = &*cell.name == "table:covered-table-cell";
            if !is_covered && &*cell.name != "table:table-cell" {
                continue;
            }
            for _ in 0..repeated(cell, "table:number-columns-repeated") {
                self.cell_count += 1;
                self.budget.step()?;
                if self.cell_count > MOST_CELLS_IN_ALL {
                    return Err(ImportError::TooLarge);
                }
                if is_covered {
                    if column >= covered_until
                        && let Some(reach) = reaching.get_mut(&column)
                        && reach.rows > 0
                    {
                        reach.rows -= 1;
                        covered_until = column + reach.span;
                        written.add(Element::named("w:tc").holding(reach.properties.clone()));
                    }
                    column += 1;
                    continue;
                }
                let span = repeated(cell, "table:number-columns-spanned");
                let rows = repeated(cell, "table:number-rows-spanned");
                let mut properties = self.cell_properties(cell, color);
                if span > 1 {
                    let span = Element::named("w:gridSpan").with("w:val", span.to_string());
                    properties.add(span);
                }
                if let Some(width) = width {
                    properties.add(width.clone());
                }
                let mut own = properties.clone();
                if rows > 1 {
                    own.add(Element::named("w:vMerge").with("w:val", "restart"));
                    properties.add(Element::named("w:vMerge"));
                }
                reaching.insert(
                    column,
                    Reach {
                        rows: rows - 1,
                        span,
                        properties,
                    },
                );
                covered_until = column + span;
                let mut cell_written = Element::named("w:tc").holding(own);
                for block in self.contents_of(cell)? {
                    cell_written.add(block);
                }
                written.add(cell_written);
                column += 1;
            }
        }
        Ok(written)
    }

    fn cell_properties(&self, cell: &'a Element, color: Option<&str>) -> Element {
        let mut properties = Element::named("w:tcPr");
        let style = cell.attribute("table:style-name");
        let look = self
            .styles
            .property("table-cell", style, "style:table-cell-properties");
        if let Some(color) = color_of(look).or(color) {
            properties.add(Element::named("w:shd").with("w:fill", hex(color)));
        }
        let Some(look) = look else {
            return properties;
        };
        let mut borders = Element::named("w:tcBorders");
        for (name, side) in SIDES {
            let line = look.attribute(side).or_else(|| look.attribute("fo:border"));
            borders.add(border(name, line.unwrap_or("none")));
        }
        properties.add(borders);
        let mut margins = Element::named("w:tcMar");
        for (name, side) in PADDINGS {
            if let Some(padding) = length(look, &[side, "fo:padding"]) {
                margins.add(Element::named(name).with("w:w", padding));
            }
        }
        properties.add(margins);
        let vertical = match look.attribute("style:vertical-align") {
            Some("middle") => Some("center"),
            Some("bottom") => Some("bottom"),
            _ => None,
        };
        if let Some(vertical) = vertical {
            properties.add(Element::named("w:vAlign").with("w:val", vertical));
        }
        let mode = look.attribute("loext:writing-mode");
        let direction = match mode.or_else(|| look.attribute("style:writing-mode")) {
            Some("bt-lr") => Some("btLr"),
            Some("tb-rl" | "tb-rl90") => Some("tbRl"),
            _ => None,
        };
        if let Some(direction) = direction {
            properties.add(Element::named("w:textDirection").with("w:val", direction));
        }
        properties
    }

    pub fn write_box_styles(&self, styles: &mut Element) {
        for kind in &self.box_styles {
            let style = Element::named("w:style")
                .with("w:type", "table")
                .with("w:styleId", kind.clone());
            styles.add(style.holding(Element::named("w:name").with("w:val", kind.clone())));
        }
    }
}
