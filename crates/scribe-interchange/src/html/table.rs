use super::reader::{Block, Reader, Surroundings};
use super::style::{BoxStyle, ElementStyle, Margin, Width};
use super::table_grid::{Grid, Slot, SourceCell};
use super::tree::Element;
use crate::ImportError;
use crate::print_colors::SHADING_COLORS;
use scribe_core::style::{BorderLine, LineStyle, MAX_BORDER_WIDTH};
use scribe_core::{
    Attributes, CellPadding, CellSide, Id, MAX_TABLE_DEPTH, MAX_TABLE_SPAN, Node, NodeKind, Rgb,
    StyleRef, TableAlignment, Text, attribute,
};

const MOST_CELLS_IN_ALL: usize = 200_000;
const MEDIUM_WIDTH: f64 = 2.25;
const SHARE_UNITS: f64 = 10_000.0;
const HAIRLINE: BorderLine = BorderLine {
    style: LineStyle::Solid,
    width: 0.75,
    color: Some(Rgb {
        red: 0x80,
        green: 0x80,
        blue: 0x80,
    }),
};
const BLACK: Rgb = Rgb {
    red: 0,
    green: 0,
    blue: 0,
};

struct Row {
    style: ElementStyle,
    is_header: bool,
}

#[derive(Default)]
struct Source {
    captions: Vec<usize>,
    columns: Vec<Option<Width>>,
    rows: Vec<Row>,
    cells: Vec<Vec<SourceCell>>,
}

impl Reader<'_> {
    pub(super) fn read_table(
        &mut self,
        index: usize,
        style: &ElementStyle,
    ) -> Result<(), ImportError> {
        self.around.starts_page |= style.shape.starts_page;
        let mut source = Source::default();
        self.collect(index, style, false, &mut source)?;
        for caption in std::mem::take(&mut source.captions) {
            self.read_caption(caption, style)?;
        }
        if self.table_depth >= MAX_TABLE_DEPTH {
            return self.read_cells_as_blocks(&source);
        }
        let grid = Grid::of(&source.cells, self.budget)?;
        self.cell_count += grid.slots.len();
        if self.cell_count > MOST_CELLS_IN_ALL {
            return Err(ImportError::TooLarge);
        }
        if grid.slots.is_empty() {
            return Ok(());
        }
        self.table_depth += 1;
        let table = Node {
            attributes: position_of(style),
            ..Node::container(NodeKind::Table)
        };
        let id = table.id;
        let at = self.nodes.len();
        self.add(table);
        let mut widths = widths_of_columns(&source, &grid);
        let mut slots = grid.slots.iter().peekable();
        for (row, written) in grid.rows.iter().enumerate() {
            let Some(written) = source.rows.get(*written) else {
                continue;
            };
            let parent = self.add_row(id, written.is_header);
            let mut row_widths = Vec::new();
            while let Some(slot) = slots.next_if(|slot| slot.row == row) {
                let width = self.read_cell(parent, slot, &written.style)?;
                row_widths.push(width.filter(|_| slot.column_span == 1));
            }
            if widths.is_none() && row_widths.len() == grid.columns.len() {
                widths = shares_of(&row_widths);
            }
        }
        if let Some(table) = self.nodes.get_mut(at) {
            let widths = widths.map(Into::into);
            table.attributes = table.attributes.with(attribute::COLUMN_WIDTHS, widths);
        }
        self.table_depth -= 1;
        Ok(())
    }

    fn collect(
        &self,
        index: usize,
        around: &ElementStyle,
        is_header: bool,
        source: &mut Source,
    ) -> Result<(), ImportError> {
        let tree = self.tree;
        for child in tree.children(index) {
            let Some(element) = tree.element(child) else {
                continue;
            };
            let mut style = self.style_of(element, &around.text)?;
            if style.shape.is_hidden {
                continue;
            }
            match element.name() {
                "caption" => source.captions.push(child),
                "colgroup" if self.has_columns(child) => {
                    self.collect(child, &style, is_header, source)?;
                }
                "col" | "colgroup" => {
                    let room = MAX_TABLE_SPAN - source.columns.len();
                    let span = span_of(element, "span").clamp(1, MAX_TABLE_SPAN).min(room);
                    let columns = std::iter::repeat_n(style.shape.width, span);
                    source.columns.extend(columns);
                }
                "thead" | "tbody" | "tfoot" => {
                    self.collect(child, &style, element.name() == "thead", source)?;
                }
                "tr" => {
                    let is_heading = |name: &str| name == "th";
                    let cells = self.cells_of(child)?;
                    let mut names = cells
                        .iter()
                        .filter_map(|cell| Some(tree.element(cell.index)?.name()));
                    let is_first = source.rows.iter().all(|row| row.is_header);
                    let is_header =
                        is_header || is_first && !cells.is_empty() && names.all(is_heading);
                    let shape = &mut style.shape;
                    shape.background = shape.background.or(around.shape.background);
                    source.rows.push(Row { style, is_header });
                    source.cells.push(cells);
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn has_columns(&self, group: usize) -> bool {
        let mut children = self.tree.children(group);
        children.any(|child| self.tree.element(child).is_some())
    }

    fn cells_of(&self, row: usize) -> Result<Vec<SourceCell>, ImportError> {
        let mut cells = Vec::new();
        for child in self.tree.children(row) {
            self.budget.step()?;
            let element = self.tree.element(child);
            let is_cell = |element: &&Element| matches!(element.name(), "td" | "th");
            if let Some(element) = element.filter(is_cell) {
                cells.push(SourceCell {
                    index: child,
                    row_span: span_of(element, "rowspan"),
                    column_span: span_of(element, "colspan"),
                });
            }
        }
        Ok(cells)
    }

    fn read_caption(&mut self, index: usize, table: &ElementStyle) -> Result<(), ImportError> {
        let Some(element) = self.tree.element(index) else {
            return Ok(());
        };
        let style = self.style_of(element, &table.text)?;
        let block = Block::of(StyleRef::Caption, &style.text, &style.shape);
        let outer = std::mem::replace(&mut self.around.block, block);
        self.read_children(index, &style.text)?;
        self.close_line(true);
        self.around.block = outer;
        Ok(())
    }

    fn read_cells_as_blocks(&mut self, source: &Source) -> Result<(), ImportError> {
        for (row, cells) in source.rows.iter().zip(&source.cells) {
            for cell in cells {
                self.read_children(cell.index, &row.style.text)?;
                self.close_line(true);
            }
        }
        Ok(())
    }

    fn add_row(&mut self, table: Id, is_header: bool) -> Id {
        let mut row = Node::container(NodeKind::Row).inside(table);
        if is_header {
            row.attributes = row.attributes.with(attribute::HEADER, Some("true".into()));
        }
        let id = row.id;
        self.nodes.push(row);
        id
    }

    fn read_cell(
        &mut self,
        row: Id,
        slot: &Slot,
        around: &ElementStyle,
    ) -> Result<Option<Width>, ImportError> {
        let mut cell = Node::container(NodeKind::Cell).inside(row);
        let id = cell.id;
        let element = slot.index.and_then(|index| self.tree.element(index));
        let Some((index, element)) = slot.index.zip(element) else {
            self.nodes.push(cell);
            self.nodes.push(Node::paragraph(Text::default()).inside(id));
            return Ok(None);
        };
        let style = Box::new(self.style_of(element, &around.text)?);
        cell.attributes = look_of(&style.shape, &around.shape)
            .with(attribute::ROW_SPAN, span_text(slot.row_span))
            .with(attribute::COLUMN_SPAN, span_text(slot.column_span));
        self.nodes.push(cell);
        let block = Block::of(StyleRef::Body, &style.text, &BoxStyle::default());
        let inside = Surroundings::of_cell(id, block);
        let outer = std::mem::replace(&mut self.around, inside);
        if !style.shape.is_hidden {
            self.read_children(index, &style.text)?;
        }
        self.close_line(true);
        let last = self.nodes.last();
        let ends_with_text = |last: &Node| last.parent == Some(id);
        if !last.is_some_and(ends_with_text) {
            self.add_paragraph(Text::default());
        }
        self.around = outer;
        Ok(style.shape.width)
    }
}

fn span_of(element: &Element, name: &str) -> usize {
    let span = element.attribute(name);
    span.and_then(|span| span.trim().parse().ok()).unwrap_or(1)
}

fn span_text(span: usize) -> Option<serde_json::Value> {
    (span > 1).then(|| span.to_string().into())
}

fn position_of(style: &ElementStyle) -> Attributes {
    let is_automatic =
        |side: CellSide| style.shape.margins[side as usize] == Some(Margin::Automatic);
    let alignment = match (is_automatic(CellSide::Left), is_automatic(CellSide::Right)) {
        (true, true) => TableAlignment::Center,
        (true, false) => TableAlignment::End,
        (false, _) => style.text.table_alignment,
    };
    let name = match alignment {
        TableAlignment::Start => None,
        TableAlignment::Center => Some("center".into()),
        TableAlignment::End => Some("end".into()),
    };
    Attributes::default().with(attribute::TABLE_ALIGNMENT, name)
}

fn look_of(cell: &BoxStyle, row: &BoxStyle) -> Attributes {
    let mut attributes = Attributes::default();
    let has_borders = cell.borders.iter().any(|side| side.style.is_some());
    for side in CellSide::ALL.into_iter().filter(|_| has_borders) {
        let given = cell.borders[side as usize];
        let width = given.width.unwrap_or(MEDIUM_WIDTH);
        let style = given.style.filter(|_| width > 0.0);
        let line = match style.unwrap_or(LineStyle::None) {
            LineStyle::None => BorderLine::NONE,
            style => BorderLine {
                style,
                width: width.min(MAX_BORDER_WIDTH),
                color: given.color.filter(|color| *color != BLACK),
            },
        };
        if line != HAIRLINE {
            let text = Some(line.text().into());
            attributes = attributes.with(side.border_attribute(), text);
        }
    }
    let own = cell.background.and_then(|painted| painted.color());
    let color = own.or_else(|| row.background?.color());
    let shading = color.map(|color| SHADING_COLORS.choice_of(color).text().into_owned());
    let vertical = cell.vertical_alignment.or(row.vertical_alignment);
    let vertical = vertical.filter(|vertical| *vertical != "top");
    attributes
        .with(attribute::SHADING, shading.map(Into::into))
        .with(attribute::PADDING, padding_of(cell).map(Into::into))
        .with(attribute::VERTICAL_ALIGNMENT, vertical.map(Into::into))
}

fn padding_of(cell: &BoxStyle) -> Option<String> {
    let [Some(top), Some(right), Some(bottom), Some(left)] = cell.padding else {
        return None;
    };
    let padding = CellPadding {
        top,
        right,
        bottom,
        left,
    };
    let text = padding.text();
    (text != CellPadding::default().text()).then_some(text)
}

fn widths_of_columns(source: &Source, grid: &Grid) -> Option<String> {
    let written = source.columns.get(..grid.written_columns)?;
    let ends = grid.columns.iter().skip(1).copied();
    let ends = ends.chain([grid.written_columns]);
    let joined: Vec<Option<Width>> = grid
        .columns
        .iter()
        .zip(ends)
        .map(|(start, end)| {
            let mut widths = written.get(*start..end)?.iter().copied();
            let first = widths.next()??;
            widths.try_fold(first, |sum, width| sum.and(width?))
        })
        .collect();
    shares_of(&joined)
}

fn shares_of(widths: &[Option<Width>]) -> Option<String> {
    let widths: Vec<Width> = widths.iter().copied().collect::<Option<_>>()?;
    let mut sums = widths.iter().skip(1);
    let total = sums.try_fold(*widths.first()?, |sum, width| sum.and(*width))?;
    if widths.iter().any(|width| width.value() <= 0.0) {
        return None;
    }
    let share = |width: &Width| {
        let units = width.value() / total.value() * SHARE_UNITS;
        units.round().max(1.0).to_string()
    };
    Some(widths.iter().map(share).collect::<Vec<_>>().join(","))
}

impl Width {
    fn value(self) -> f64 {
        match self {
            Self::Points(value) | Self::Percent(value) | Self::Share(value) => value,
        }
    }

    fn and(self, other: Self) -> Option<Self> {
        Some(match (self, other) {
            (Self::Points(one), Self::Points(other)) => Self::Points(one + other),
            (Self::Percent(one), Self::Percent(other)) => Self::Percent(one + other),
            (Self::Share(one), Self::Share(other)) => Self::Share(one + other),
            _ => return None,
        })
    }
}
