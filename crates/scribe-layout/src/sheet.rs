const TOP_MARGIN: f32 = 48.0;
const NARROWEST_COLUMN: f32 = 100.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sheet {
    Endless { width: f32, margin: f32 },
}

impl Sheet {
    pub fn endless(width: f32) -> Self {
        Self::Endless {
            width: width.max(NARROWEST_COLUMN),
            margin: TOP_MARGIN,
        }
    }

    pub fn column_width(&self) -> f32 {
        match self {
            Self::Endless { width, .. } => *width,
        }
    }

    pub(crate) fn top_margin(&self) -> f64 {
        match self {
            Self::Endless { margin, .. } => f64::from(*margin),
        }
    }
}
