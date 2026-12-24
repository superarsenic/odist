use crate::{Id, Operation, Position};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    User,
    Undo,
    Redo,
    Vim,
    Import,
    Remote,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UndoGrouping {
    #[default]
    Separate,
    Typing,
    Backspace,
    ForwardDelete,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub anchor: Position,
    pub caret: Position,
}

impl Selection {
    pub const fn at(position: Position) -> Self {
        Self {
            anchor: position,
            caret: position,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.caret
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EventRef {
    pub agent: Id,
    pub sequence: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transaction {
    pub id: Id,
    pub author: Id,
    pub timestamp_ms: i64,
    pub origin: Origin,
    pub grouping: UndoGrouping,
    pub operations: Vec<Operation>,
    pub selection_before: Option<Selection>,
    pub selection_after: Option<Selection>,
}
