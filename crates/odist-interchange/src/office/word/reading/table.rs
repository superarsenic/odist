use super::Reader;
use super::blocks::{Place, is_wrapper};
use super::format::{TextFormat, fill_of, is_on, points, rgb, twentieths};
use super::styles::{Role, shows_part};
use crate::ImportError;
use crate::export::{HAIRLINE_COLOR, HAIRLINE_WIDTH};
use crate::html::{Grid, SourceCell};
use crate::office::tree::Element;
use crate::print_colors::{SHADING_COLORS, TEXT_COLORS};
use odist_core::style::{BorderLine, BoxStyleRef, LineStyle, MAX_BORDER_WIDTH};
use odist_core::{
    AnnotationRole, Attributes, CellPadding, CellSide, ColorChoice, Id, Look, MAX_ROW_HEIGHT,
    MAX_TABLE_DEPTH, MAX_TABLE_SPAN, Marks, Node, NodeKind, Rgb, Text, attribute,
};
use std::collections::HashMap;

const SHARE_UNITS: f64 = 10_000.0;
const MOST_CELLS_IN_ALL: usize = 200_000;
const NO_CELL: usize = usize::MAX;
const EIGHTHS: f64 = 8.0;
const THINNEST_SHOWN: f64 = 0.5;
const NEARLY_FULL: f64 = 0.98;
const NEARLY_EVEN: f64 = 0.002;
const FULL_PERCENT: f64 = 5_000.0;
const WHITE: Rgb = Rgb {
    red: 255,
    green: 255,
    blue: 255,
};
const PARTS: [&str; 8] = [
    "band1Vert",
    "band2Vert",
    "band1Horz",
    "band2Horz",
    "firstCol",
    "lastCol",
    "firstRow",
    "lastRow",
];

struct Row<'a> {
    element: &'a Element,
    cells: Vec<SourceCell>,
}

#[derive(Clone, Copy)]
struct Written<'a> {
    first: &'a Element,
    last: &'a Element,
}

struct Shown {
    first_row: bool,
    last_row: bool,
    first_column: bool,
    last_column: bool,
    row_bands: bool,
    column_bands: bool,
}

struct Style<'a> {
    chain: Vec<&'a Element>,
    own: Option<&'a Element>,
    shown: Shown,
    rows: usize,
    columns: usize,
}

#[derive(Clone, Copy)]
struct Spot {
    row: usize,
    column: usize,
    end_row: usize,
    end_column: usize,
}

impl Style<'_> {
    fn has_part(&self, part: &str, spot: Spot) -> bool {
        let shown = &self.shown;
        let is_first_row = shown.first_row && spot.row == 0;
        let is_last_row = shown.last_row && spot.end_row == self.rows && self.rows > 1;
        let is_first_column = shown.first_column && spot.column == 0;
        let is_last_column = shown.last_column && spot.end_column == self.columns;
        let row_band = (spot.row.wrapping_sub(usize::from(shown.first_row))) % 2;
        let column_band = (spot.column.wrapping_sub(usize::from(shown.first_column))) % 2;
        let has_row_band = shown.row_bands && !is_first_row && !is_last_row;
        let has_column_band = shown.column_bands && !is_first_column && !is_last_column;
        match part {
            "band1Vert" => has_column_band && column_band == 0,
            "band2Vert" => has_column_band && column_band == 1,
            "band1Horz" => has_row_band && row_band == 0,
            "band2Horz" => has_row_band && row_band == 1,
            "firstCol" => is_first_column,
            "lastCol" => is_last_column,
            "firstRow" => is_first_row,
            "lastRow" => is_last_row,
            _ => false,
        }
    }

    fn parts_at(&self, spot: Spot) -> Vec<(&'static str, &Element)> {
        let mut found = Vec::new();
        for part in PARTS {
            if !self.has_part(part, spot) {
                continue;
            }
            for style in &self.chain {
                let mut parts = style.all("w:tblStylePr");
                let own = parts.find(|own| own.attribute("w:type") == Some(part));
                found.extend(own.map(|own| (part, own)));
            }
        }
        found
    }

    fn borders(&self) -> impl Iterator<Item = &Element> {
        let of_styles = self.chain.iter().filter_map(|style| style.child("w:tblPr"));
        let all = of_styles.chain(self.own);
        all.filter_map(|properties| properties.child("w:tblBorders"))
    }

    fn padding(&self, cell: Option<&Element>) -> Option<CellPadding> {
        let of_styles = self.chain.iter().filter_map(|style| style.child("w:tblPr"));
        let of_table = of_styles.chain(self.own);
        let of_table = of_table.filter_map(|properties| properties.child("w:tblCellMar"));
        let own = cell.and_then(|cell| cell.child("w:tcMar"));
        let mut sides = [0, 108, 0, 108];
        let mut is_given = false;
        for margins in of_table.chain(own) {
            for (side, names) in sides.iter_mut().zip([
                ["w:top", "w:top"],
                ["w:right", "w:end"],
                ["w:bottom", "w:bottom"],
                ["w:left", "w:start"],
            ]) {
                let given = names.iter().find_map(|name| margins.child(name));
                if let Some(length) = given
                    .and_then(|given| given.attribute("w:w"))
                    .and_then(twentieths)
                {
                    is_given |= length != *side;
                    *side = length;
                }
            }
        }
        let [top, right, bottom, left] = sides.map(points);
        is_given.then_some(CellPadding {
            top,
            right,
            bottom,
            left,
        })
    }
}

fn line_of(border: &Element) -> BorderLine {
    let style = match border.attribute("w:val").unwrap_or("single") {
        "nil" | "none" => return BorderLine::NONE,
        name if name.starts_with("dotted") => LineStyle::Dotted,
        name if name.starts_with("dash") || name.starts_with("dot") => LineStyle::Dashed,
        "double" | "triple" => LineStyle::Double,
        _ => LineStyle::Solid,
    };
    let width = border.number::<f64>("w:sz").unwrap_or(4.0) / EIGHTHS;
    let width = width.clamp(0.0, MAX_BORDER_WIDTH);
    let color = border.attribute("w:color").and_then(rgb);
    let is_hairline = color == Rgb::from_text(HAIRLINE_COLOR) && width <= HAIRLINE_WIDTH;
    if is_hairline || color.is_none() && width <= THINNEST_SHOWN {
        return BorderLine {
            style,
            ..BorderLine::HAIRLINE
        };
    }
    BorderLine {
        style,
        width,
        color,
    }
}

fn side_names(side: CellSide) -> [&'static str; 2] {
    match side {
        CellSide::Top => ["w:top", "w:top"],
        CellSide::Right => ["w:right", "w:end"],
        CellSide::Bottom => ["w:bottom", "w:bottom"],
        CellSide::Left => ["w:left", "w:start"],
    }
}

fn border_in(borders: &Element, side: CellSide, is_outer: bool) -> Option<BorderLine> {
    if is_outer {
        let mut names = side_names(side).into_iter();
        return names.find_map(|name| borders.child(name)).map(line_of);
    }
    let name = if side.is_horizontal() {
        "w:insideH"
    } else {
        "w:insideV"
    };
    borders.child(name).map(line_of)
}

fn collect<'a>(around: &'a Element, wanted: &str, found: &mut Vec<&'a Element>) {
    for child in around.elements() {
        if *child.name == *wanted {
            found.push(child);
        } else if &*child.name == "w:sdt" || is_wrapper(&child.name) {
            collect(child, wanted, found);
        }
    }
}

fn number_of(properties: Option<&Element>, name: &str) -> Option<usize> {
    properties?.child(name)?.number("w:val")
}

impl<'a> Reader<'a> {
    pub fn read_table(&mut self, table: &'a Element, place: &Place) -> Result<(), ImportError> {
        let mut written = Vec::new();
        collect(table, "w:tr", &mut written);
        let mut cells: Vec<Written<'a>> = Vec::new();
        let rows = self.rows_of(&written, &mut cells)?;
        let properties = table.child("w:tblPr");
        let style = properties.and_then(|all| all.child("w:tblStyle")?.attribute("w:val"));
        if let [cell] = cells.as_slice()
            && self.table_depth < MAX_TABLE_DEPTH
        {
            let cell = cell.first;
            let kind = style.and_then(|style| self.styles.box_named(style, self.sheet));
            let label = self.box_label(cell);
            let labelled = || Some(self.styles.box_labelled(label.as_deref()?, self.sheet));
            if let Some(kind) = kind.or_else(labelled) {
                return self.read_box(cell, &written, (kind, label), place);
            }
        }
        if self.table_depth >= MAX_TABLE_DEPTH {
            for cell in cells {
                self.read_blocks(cell.first, place)?;
            }
            return Ok(());
        }
        let sources: Vec<Vec<SourceCell>> = rows.iter().map(|row| row.cells.clone()).collect();
        let grid = Grid::of(&sources, self.budget)?;
        self.cell_count += grid.slots.len();
        if self.cell_count > MOST_CELLS_IN_ALL {
            return Err(ImportError::TooLarge);
        }
        if grid.slots.is_empty() {
            return Ok(());
        }
        self.table_depth += 1;
        let look = properties.and_then(|all| all.child("w:tblLook"));
        let style = Style {
            chain: style
                .map(|style| self.styles.table_chain(style))
                .unwrap_or_default(),
            own: properties,
            shown: Shown {
                first_row: shows_part(look, "w:firstRow", 0x20, true),
                last_row: shows_part(look, "w:lastRow", 0x40, false),
                first_column: shows_part(look, "w:firstColumn", 0x80, true),
                last_column: shows_part(look, "w:lastColumn", 0x100, false),
                row_bands: !shows_part(look, "w:noHBand", 0x200, false),
                column_bands: !shows_part(look, "w:noVBand", 0x400, true),
            },
            rows: grid.rows.len(),
            columns: grid.columns.len(),
        };
        let (attributes, widths) = shape_of_table(table, &grid, place.width);
        let node = Node {
            attributes,
            ..Node::container(NodeKind::Table)
        };
        let id = self.add(node.inside(place.parent));
        let mut slots = grid.slots.iter().peekable();
        for (index, written) in grid.rows.iter().enumerate() {
            let Some(row) = rows.get(*written) else {
                continue;
            };
            let parent = self.add_row(id, row.element);
            while let Some(slot) = slots.next_if(|slot| slot.row == index) {
                let element = slot.index.and_then(|index| cells.get(index)).copied();
                let spot = Spot {
                    row: slot.row,
                    column: slot.column,
                    end_row: slot.row + slot.row_span,
                    end_column: slot.column + slot.column_span,
                };
                let covered = widths.get(spot.column..spot.end_column);
                let width: f64 = covered.unwrap_or_default().iter().sum();
                self.read_cell(parent, element, spot, (&style, width), place)?;
            }
        }
        self.table_depth -= 1;
        Ok(())
    }

    fn rows_of(
        &self,
        written: &[&'a Element],
        cells: &mut Vec<Written<'a>>,
    ) -> Result<Vec<Row<'a>>, ImportError> {
        let mut rows: Vec<Row<'a>> = Vec::new();
        let mut reaching: HashMap<usize, (usize, usize)> = HashMap::new();
        for element in written {
            self.budget.step()?;
            let properties = element.child("w:trPr");
            let gap = |name| number_of(properties, name).unwrap_or(0).min(MAX_TABLE_SPAN);
            let mut row = Row {
                element,
                cells: Vec::new(),
            };
            let mut column = 0;
            let add_gap = |row: &mut Row, count: usize| {
                if count > 0 {
                    row.cells.push(SourceCell {
                        index: NO_CELL,
                        row_span: 1,
                        column_span: count,
                    });
                }
            };
            add_gap(&mut row, gap("w:gridBefore"));
            column += gap("w:gridBefore");
            let mut found = Vec::new();
            collect(element, "w:tc", &mut found);
            for cell in found {
                self.budget.step()?;
                let properties = cell.child("w:tcPr");
                let span = number_of(properties, "w:gridSpan").unwrap_or(1);
                let span = span.clamp(1, MAX_TABLE_SPAN);
                let merge = properties.and_then(|all| all.child("w:vMerge"));
                let is_start =
                    merge.is_some_and(|merge| merge.attribute("w:val") == Some("restart"));
                let above = reaching.get(&column).copied();
                if merge.is_some()
                    && !is_start
                    && let Some((row, index)) = above
                    && let Some(above) = rows.get_mut(row).and_then(|row| row.cells.get_mut(index))
                {
                    above.row_span += 1;
                    if let Some(written) = cells.get_mut(above.index) {
                        written.last = cell;
                    }
                    column += span;
                    continue;
                }
                if merge.is_some() {
                    reaching.insert(column, (rows.len(), row.cells.len()));
                } else {
                    reaching.remove(&column);
                }
                row.cells.push(SourceCell {
                    index: cells.len(),
                    row_span: 1,
                    column_span: span,
                });
                cells.push(Written {
                    first: cell,
                    last: cell,
                });
                column += span;
            }
            add_gap(&mut row, gap("w:gridAfter"));
            rows.push(row);
        }
        Ok(rows)
    }

    fn row_annotations(&mut self, element: &Element) -> odist_core::AnnotationSet {
        let properties = element.child("w:trPr");
        let mut marks = Vec::new();
        for (name, role) in [
            ("w:ins", AnnotationRole::Insertion),
            ("w:del", AnnotationRole::Deletion),
        ] {
            if let Some(change) = properties.and_then(|all| all.child(name)) {
                marks.push(self.changes.mark(change, role, None));
            }
        }
        marks.into_iter().collect()
    }

    fn add_row(&mut self, table: Id, element: &Element) -> Id {
        let properties = element.child("w:trPr");
        let has = |name| {
            properties
                .and_then(|all| all.child(name))
                .is_some_and(is_on)
        };
        let yes = |is_set: bool| is_set.then(|| "true".into());
        let height = properties.and_then(|all| all.child("w:trHeight")?.attribute("w:val"));
        let height = height.and_then(twentieths).filter(|height| *height > 0);
        let height = height.map(|height| points(height).min(MAX_ROW_HEIGHT));
        let mut row = Node::container(NodeKind::Row).inside(table);
        row.annotations = self.row_annotations(element);
        row.attributes = row
            .attributes
            .with(attribute::HEADER, yes(has("w:tblHeader")))
            .with(attribute::ROW_BREAKS, yes(!has("w:cantSplit")))
            .with(
                attribute::ROW_HEIGHT,
                height.map(|height| format!("{height:.2}").into()),
            );
        self.add(row)
    }

    fn read_cell(
        &mut self,
        row: Id,
        written: Option<Written<'a>>,
        spot: Spot,
        (style, width): (&Style, f64),
        place: &Place,
    ) -> Result<(), ImportError> {
        let element = written.map(|written| written.first);
        let properties = element.and_then(|element| element.child("w:tcPr"));
        let below = written.and_then(|written| written.last.child("w:tcPr"));
        let span = |from: usize, to: usize| (to - from > 1).then(|| (to - from).into());
        let mut cell = Node::container(NodeKind::Cell).inside(row);
        cell.attributes = look_of(style, [properties, below], spot, element.is_none())
            .with(attribute::ROW_SPAN, span(spot.row, spot.end_row))
            .with(attribute::COLUMN_SPAN, span(spot.column, spot.end_column));
        let id = self.add(cell);
        let mut look = Look::default();
        let mut color = None;
        for (_, part) in style.parts_at(spot) {
            let text = TextFormat::read(part.child("w:rPr"), &self.parts.theme);
            look |= text.look();
            color = text.color.unwrap_or(color);
        }
        let padding = style.padding(properties).unwrap_or_default();
        let inside = Place {
            parent: Some(id),
            width: (width - padding.left - padding.right).max(1.0),
            is_in_cell: true,
            look,
            color,
            ..place.clone()
        };
        let before = self.nodes.len();
        if let Some(element) = element {
            self.read_container(element, &inside)?;
            self.trim_frame(id, before);
        }
        let mut children = self.nodes.iter().skip(before);
        let is_filled =
            children.any(|node| node.parent == Some(id) && node.kind != NodeKind::Table);
        if !is_filled {
            self.add(Node::paragraph(Text::default()).inside(id));
        }
        Ok(())
    }

    fn box_label(&self, cell: &'a Element) -> Option<String> {
        let first = cell.child("w:p")?;
        let is_label = self.shape_of(first, false).word.role == Role::BoxLabel;
        is_label.then(|| first.text().trim().to_owned())
    }

    fn read_box(
        &mut self,
        cell: &'a Element,
        rows: &[&'a Element],
        (kind, label): (BoxStyleRef, Option<String>),
        place: &Place,
    ) -> Result<(), ImportError> {
        self.table_depth += 1;
        let mut node = Node::container(NodeKind::Callout).inside(place.parent);
        node.attributes = node
            .attributes
            .with(attribute::CALLOUT_KIND, Some(kind.name().into()));
        let usual = self.sheet.resolved().callout(&node);
        let borders = cell.within(&["w:tcPr", "w:tcBorders"]);
        let edge = borders.and_then(|borders| {
            let left = border_in(borders, CellSide::Left, true)?;
            left.color.filter(|_| left.is_drawn())
        });
        let edge = edge.map(|color| TEXT_COLORS.choice_of(color));
        let own_color = edge.filter(|edge| {
            let shown = usual
                .look
                .edge_color
                .map(|color| TEXT_COLORS.printed(color));
            shown != Some(TEXT_COLORS.printed(*edge)) && usual.look.edge_color.is_some()
        });
        let title = label.filter(|label| usual.label.as_deref() != Some(label));
        node.attributes = node
            .attributes
            .with(
                attribute::CALLOUT_COLOR,
                own_color.map(|color| color.text().into()),
            )
            .with(attribute::CALLOUT_TITLE, title.map(Into::into));
        if let [row] = rows {
            node.annotations = self.row_annotations(row);
        }
        let id = self.add(node);
        let width = cell.within(&["w:tcPr", "w:tcW"]);
        let width = width.filter(|width| width.attribute("w:type") == Some("dxa"));
        let width = width.and_then(|width| width.attribute("w:w"));
        let width = width.and_then(twentieths).map(points);
        let margins = cell.within(&["w:tcPr", "w:tcMar"]);
        let margins = margins.into_iter().flat_map(|margins| {
            let sides = ["w:left", "w:right"].into_iter();
            sides.filter_map(|side| margins.child(side)?.attribute("w:w").and_then(twentieths))
        });
        let margins: f64 = margins.map(points).sum();
        let inside = Place {
            parent: Some(id),
            width: width.map_or(place.width, |width| (width - margins).max(1.0)),
            boxed: usual.look.text_within(Marks::default()),
            ..place.clone()
        };
        let before = self.nodes.len();
        self.skips_label = true;
        self.read_container(cell, &inside)?;
        self.skips_label = false;
        self.trim_frame(id, before);
        if self.nodes.len() == before {
            self.add(Node::paragraph(Text::default()).inside(id));
        }
        self.table_depth -= 1;
        Ok(())
    }
}

fn look_of(
    style: &Style,
    [cell, below]: [Option<&Element>; 2],
    spot: Spot,
    is_gap: bool,
) -> Attributes {
    let parts = style.parts_at(spot);
    let mut attributes = Attributes::default();
    for side in CellSide::ALL {
        let is_outer = match side {
            CellSide::Top => spot.row == 0,
            CellSide::Bottom => spot.end_row == style.rows,
            CellSide::Left => spot.column == 0,
            CellSide::Right => spot.end_column == style.columns,
        };
        let mut line = None;
        for borders in style.borders() {
            line = border_in(borders, side, is_outer).or(line);
        }
        for (part, own) in &parts {
            let is_row = part.ends_with("Row") || part.ends_with("Horz");
            let is_edge = is_outer || is_row == side.is_horizontal();
            let borders = own.within(&["w:tcPr", "w:tcBorders"]);
            line = borders
                .and_then(|borders| border_in(borders, side, is_edge))
                .or(line);
        }
        let own = if side == CellSide::Bottom {
            below
        } else {
            cell
        };
        line = own
            .and_then(|own| own.child("w:tcBorders"))
            .and_then(|borders| border_in(borders, side, true))
            .or(line);
        let line = line.filter(|_| !is_gap).unwrap_or(BorderLine::NONE);
        if line != BorderLine::HAIRLINE {
            let text = Some(line.text().into());
            attributes = attributes.with(side.border_attribute(), text);
        }
    }
    let of_styles = style.chain.iter().filter_map(|style| style.child("w:tcPr"));
    let of_parts = parts.iter().filter_map(|(_, part)| part.child("w:tcPr"));
    let mut fill = None;
    let mut vertical = None;
    for properties in of_styles.chain(of_parts).chain(cell) {
        if let Some(shading) = properties.child("w:shd") {
            fill = fill_of(shading);
        }
        if let Some(alignment) = properties.child("w:vAlign") {
            vertical = match alignment.attribute("w:val") {
                Some("center") => Some("middle"),
                Some("bottom") => Some("bottom"),
                _ => None,
            };
        }
    }
    let fill = fill.filter(|fill| *fill != WHITE);
    let shading = fill.map(|fill| ColorChoice::text(SHADING_COLORS.choice_of(fill)).into_owned());
    let direction = cell.and_then(|cell| cell.child("w:textDirection")?.attribute("w:val"));
    let direction = match direction {
        Some("btLr" | "lr") => Some("up"),
        Some("tbRl" | "rl" | "tbRlV" | "rlV") => Some("down"),
        _ => None,
    };
    let padding = style.padding(cell).map(CellPadding::text);
    let padding = padding.filter(|padding| *padding != CellPadding::default().text());
    attributes
        .with(attribute::SHADING, shading.map(Into::into))
        .with(attribute::PADDING, padding.map(Into::into))
        .with(attribute::VERTICAL_ALIGNMENT, vertical.map(Into::into))
        .with(attribute::TEXT_DIRECTION, direction.map(Into::into))
}

fn shape_of_table(table: &Element, grid: &Grid, room: f64) -> (Attributes, Vec<f64>) {
    let columns = table.child("w:tblGrid");
    let columns = columns.into_iter().flat_map(|grid| grid.all("w:gridCol"));
    let written: Vec<f64> = columns
        .map(|column| {
            column
                .attribute("w:w")
                .and_then(twentieths)
                .map_or(0.0, points)
        })
        .collect();
    let ends = grid.columns.iter().skip(1).copied();
    let ends = ends.chain([grid.written_columns]);
    let widths = grid.columns.iter().zip(ends);
    let widths: Option<Vec<f64>> = widths
        .map(|(start, end)| {
            let width: f64 = written.get(*start..end)?.iter().sum();
            (width > 0.0).then_some(width)
        })
        .collect();
    let count = grid.columns.len().max(1);
    let widths = widths.unwrap_or_else(|| vec![room / count as f64; count]);
    let total: f64 = widths.iter().sum();
    let properties = table.child("w:tblPr");
    let wanted = properties.and_then(|all| all.child("w:tblW"));
    let percent = wanted.filter(|wanted| wanted.attribute("w:type") == Some("pct"));
    let percent = percent.and_then(|wanted| {
        let text = wanted.attribute("w:w")?;
        match text.strip_suffix('%') {
            Some(percent) => percent.parse::<f64>().ok().map(|percent| percent / 100.0),
            None => text.parse::<f64>().ok().map(|part| part / FULL_PERCENT),
        }
    });
    let share = percent.unwrap_or(total / room).clamp(0.01, 1.0);
    let share = if share > NEARLY_FULL { 1.0 } else { share };
    let widths: Vec<f64> = widths.iter().map(|width| width / total * share).collect();
    let units = |share: &f64| (share * SHARE_UNITS).round().max(1.0).to_string();
    let text = widths.iter().map(units).collect::<Vec<_>>().join(",");
    let even = 1.0 / count as f64;
    let is_even = widths
        .iter()
        .all(|width| (width - even).abs() < NEARLY_EVEN);
    let alignment = properties.and_then(|all| all.child("w:jc")?.attribute("w:val"));
    let alignment = match alignment {
        Some("center") => Some("center"),
        Some("right" | "end") => Some("end"),
        _ => None,
    };
    let indent = properties.and_then(|all| all.child("w:tblInd")?.attribute("w:w"));
    let indent = indent.and_then(twentieths).map(points);
    let indent = indent.filter(|indent| *indent >= 1.0 && alignment.is_none() && share < 1.0);
    let indent = indent.map(|indent| (indent / room * SHARE_UNITS).round().to_string());
    let attributes = Attributes::default()
        .with(attribute::COLUMN_WIDTHS, (!is_even).then(|| text.into()))
        .with(attribute::TABLE_ALIGNMENT, alignment.map(Into::into))
        .with(attribute::TABLE_INDENT, indent.map(Into::into));
    (
        attributes,
        widths.iter().map(|share| share * room).collect(),
    )
}
