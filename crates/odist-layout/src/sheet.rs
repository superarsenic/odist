use crate::flow::on_grid;
use crate::units::layout_units;
use odist_core::{MAX_TEXT_COLUMNS, PageSetup};
use std::ops::RangeInclusive;
use std::sync::Arc;

const ENDLESS_MARGIN: f32 = 48.0;
const NARROWEST_COLUMN: f32 = 100.0;
const PAGE_GAP: f32 = 28.0;
const SHORTEST_COLUMN: f32 = 1.0;
const SHARE_OF_GAP_IN_SPREAD: f32 = 1.0 / 14.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Arrangement {
    #[default]
    OnePerRow,
    Facing {
        first_is_alone: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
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

#[derive(Clone, Debug, PartialEq)]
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
    arrangement: Arrangement,
    setup: Arc<PageSetup>,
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
            arrangement: Arrangement::default(),
            setup: Arc::new(setup.clone()),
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
    pub fn arranged(self, arrangement: Arrangement) -> Self {
        Self {
            arrangement,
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

    pub fn row_width(&self) -> f32 {
        if self.has_facing_pages() {
            self.distance_to_facing_page() + self.width
        } else {
            self.width
        }
    }

    pub fn page_left_near(&self, x: f32) -> f32 {
        let middle = self.distance_to_facing_page() - self.margin_left - self.gap_in_spread() / 2.0;
        if self.has_facing_pages() && x >= middle {
            self.distance_to_facing_page()
        } else {
            0.0
        }
    }

    pub(crate) fn has_facing_pages(&self) -> bool {
        self.arrangement != Arrangement::OnePerRow
    }

    fn gap_in_spread(&self) -> f32 {
        self.gap_between_pages * SHARE_OF_GAP_IN_SPREAD
    }

    fn distance_to_facing_page(&self) -> f32 {
        self.width + self.gap_in_spread()
    }

    fn place_in_rows(&self, page: u32) -> (u32, bool) {
        match self.arrangement {
            Arrangement::OnePerRow => (page, false),
            Arrangement::Facing { first_is_alone } => {
                let place = page + u32::from(first_is_alone);
                (place / 2, place % 2 == 1)
            }
        }
    }

    pub(crate) fn is_on_the_right(&self, page: u32) -> bool {
        self.place_in_rows(page).1
    }

    pub(crate) fn page_left(&self, page: u32) -> f32 {
        if self.is_on_the_right(page) {
            self.distance_to_facing_page()
        } else {
            0.0
        }
    }

    fn row_top(&self, row: u32) -> f64 {
        let gap = f64::from(self.gap_between_pages);
        gap + f64::from(row) * (f64::from(self.height) + gap)
    }

    pub(crate) fn page_top(&self, page: u32) -> f64 {
        self.row_top(self.place_in_rows(page).0)
    }

    pub(crate) fn height_of_pages(&self, page_count: u32) -> f64 {
        let last = page_count.max(1) - 1;
        self.row_top(self.place_in_rows(last).0 + 1)
    }

    pub(crate) fn text_top(&self, page: u32) -> f64 {
        self.page_top(page) + f64::from(self.margin_top)
    }

    pub(crate) fn pages_at(&self, y: f64, page_count: u32) -> RangeInclusive<u32> {
        let last = page_count.max(1) - 1;
        let gap = f64::from(self.gap_between_pages);
        let row = ((y - gap / 2.0) / (f64::from(self.height) + gap)).floor();
        let row = row.clamp(0.0, f64::from(self.place_in_rows(last).0)) as u32;
        match self.arrangement {
            Arrangement::OnePerRow => row..=row,
            Arrangement::Facing { first_is_alone } => {
                let before = u32::from(first_is_alone);
                let left = (2 * row).saturating_sub(before);
                left..=(2 * row + 1 - before).min(last)
            }
        }
    }

    pub(crate) fn page_at(&self, x: f32, y: f64, page_count: u32) -> u32 {
        let pages = self.pages_at(y, page_count);
        if self.page_left_near(x) > 0.0 {
            *pages.end()
        } else {
            *pages.start()
        }
    }
}
