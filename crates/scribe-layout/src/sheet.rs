use crate::flow::on_grid;
use crate::units::layout_units;
use scribe_core::{MAX_TEXT_COLUMNS, PageSetup};

const ENDLESS_MARGIN: f32 = 48.0;
const NARROWEST_COLUMN: f32 = 100.0;
const PAGE_GAP: f32 = 28.0;
const SHORTEST_COLUMN: f32 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sheet {
    Endless { width: f32, margin: f32 },
    Pages(Paper),
}

impl Sheet {
    pub fn endless(width: f32) -> Self {
        Self::Endless {
            width: width.max(NARROWEST_COLUMN),
            margin: ENDLESS_MARGIN,
        }
    }

    pub fn pages(setup: &PageSetup) -> Self {
        Self::Pages(Paper::new(setup))
    }

    pub(crate) fn columns(&self) -> Columns {
        match self {
            Self::Endless { width, .. } => Columns {
                usual: 1,
                widths: [*width; MAX_TEXT_COLUMNS as usize],
            },
            Self::Pages(paper) => Columns {
                usual: paper.columns,
                widths: std::array::from_fn(|index| {
                    paper.column_width(u8::try_from(index + 1).unwrap_or(MAX_TEXT_COLUMNS))
                }),
            },
        }
    }

    pub(crate) fn paper(&self) -> Option<&Paper> {
        match self {
            Self::Endless { .. } => None,
            Self::Pages(paper) => Some(paper),
        }
    }

    pub(crate) fn top_margin(&self) -> f64 {
        match self {
            Self::Endless { margin, .. } => f64::from(*margin),
            Self::Pages(_) => 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Columns {
    pub(crate) usual: u8,
    widths: [f32; MAX_TEXT_COLUMNS as usize],
}

impl Columns {
    pub(crate) fn width(&self, columns: u8) -> f32 {
        let index = usize::from(columns.clamp(1, MAX_TEXT_COLUMNS)) - 1;
        self.widths[index]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paper {
    pub width: f32,
    pub height: f32,
    pub margin_top: f32,
    pub margin_right: f32,
    pub margin_bottom: f32,
    pub margin_left: f32,
    pub columns: u8,
    pub column_gap: f32,
    pub gap_between_pages: f32,
    pub pages_before: u32,
    setup: PageSetup,
}

impl Paper {
    pub fn new(setup: &PageSetup) -> Self {
        let geometry = setup.in_points();
        Self {
            width: layout_units(geometry.width),
            height: layout_units(geometry.height),
            margin_top: layout_units(geometry.margins.top),
            margin_right: layout_units(geometry.margins.right),
            margin_bottom: layout_units(geometry.margins.bottom),
            margin_left: layout_units(geometry.margins.left),
            columns: geometry.columns,
            column_gap: layout_units(geometry.column_gap),
            gap_between_pages: PAGE_GAP,
            pages_before: 0,
            setup: *setup,
        }
    }

    #[must_use]
    pub fn with_gap_between_pages(self, gap: f32) -> Self {
        Self {
            gap_between_pages: gap,
            ..self
        }
    }

    #[must_use]
    pub fn after_pages(self, pages_before: u32) -> Self {
        Self {
            pages_before,
            ..self
        }
    }

    pub(crate) fn setup(&self) -> &PageSetup {
        &self.setup
    }

    fn text_width(&self) -> f32 {
        self.width - self.margin_left - self.margin_right
    }

    pub(crate) fn column_width(&self, columns: u8) -> f32 {
        let columns = f32::from(columns);
        (self.text_width() - self.column_gap * (columns - 1.0)) / columns
    }

    pub(crate) fn column_stride(&self, columns: u8) -> f32 {
        self.column_width(columns) + self.column_gap
    }

    pub(crate) fn column_height(&self) -> f32 {
        on_grid(self.height - self.margin_top - self.margin_bottom).max(SHORTEST_COLUMN)
    }

    pub(crate) fn page_top(&self, page: u32) -> f64 {
        let gap = f64::from(self.gap_between_pages);
        gap + f64::from(page) * (f64::from(self.height) + gap)
    }

    pub(crate) fn text_top(&self, page: u32) -> f64 {
        self.page_top(page) + f64::from(self.margin_top)
    }

    pub(crate) fn page_at(&self, y: f64, page_count: u32) -> u32 {
        let gap = f64::from(self.gap_between_pages);
        let index = ((y - gap / 2.0) / (f64::from(self.height) + gap)).floor();
        index.clamp(0.0, f64::from(page_count.max(1) - 1)) as u32
    }
}
