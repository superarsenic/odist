use crate::{Bias, Id, Operation, Position};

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

impl Transaction {
    pub fn new(operations: Vec<Operation>) -> Self {
        Self {
            id: Id::generate(),
            author: Id::NIL,
            timestamp_ms: 0,
            origin: Origin::User,
            grouping: UndoGrouping::Separate,
            operations,
            selection_before: None,
            selection_after: None,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.operations.is_empty()
    }

    #[must_use]
    pub fn at_time(self, timestamp_ms: i64) -> Self {
        Self {
            timestamp_ms,
            ..self
        }
    }

    #[must_use]
    pub fn from_origin(self, origin: Origin) -> Self {
        Self { origin, ..self }
    }

    #[must_use]
    pub fn followed_by(mut self, next: Self) -> Self {
        self.operations.extend(next.operations);
        self.selection_after = next.selection_after;
        self.grouping = UndoGrouping::Separate;
        self
    }

    pub fn inverted_operations(&self) -> impl Iterator<Item = Operation> {
        self.operations.iter().rev().map(Operation::invert)
    }

    pub fn map_position(&self, position: Position, bias: Bias) -> Option<Position> {
        self.operations
            .iter()
            .try_fold(position, |position, operation| {
                operation.map_position(position, bias)
            })
    }

    pub fn sequence_length(&self) -> u64 {
        let covered: u64 = self.operations.iter().map(Operation::sequence_length).sum();
        covered.max(1)
    }
}
