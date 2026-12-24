#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Mode {
    #[default]
    Normal,
    Insert,
    Replace,
    Visual,
    VisualLine,
    VisualCells,
    CommandLine,
}

impl Mode {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Normal => "NORMAL",
            Self::Insert => "INSERT",
            Self::Replace => "REPLACE",
            Self::Visual => "VISUAL",
            Self::VisualLine => "VISUAL LINE",
            Self::VisualCells => "CELLS",
            Self::CommandLine => "COMMAND",
        }
    }

    pub const fn is_visual(self) -> bool {
        matches!(self, Self::Visual | Self::VisualLine | Self::VisualCells)
    }

    pub const fn is_typing(self) -> bool {
        matches!(self, Self::Insert | Self::Replace)
    }
}
