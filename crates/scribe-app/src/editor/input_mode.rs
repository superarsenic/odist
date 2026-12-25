use scribe_layout::CaretShape;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputMode {
    #[default]
    Typing,
    TypingOver,
    Commands,
    CommandLine,
    Cells,
}

impl InputMode {
    pub const fn takes_text(self) -> bool {
        matches!(self, Self::Typing | Self::TypingOver)
    }

    pub const fn caret(self) -> CaretShape {
        match self {
            Self::Typing | Self::CommandLine => CaretShape::Bar,
            Self::TypingOver | Self::Commands | Self::Cells => CaretShape::Block,
        }
    }

    pub const fn selects_whole_cells(self) -> bool {
        matches!(self, Self::Cells)
    }
}
