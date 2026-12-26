use crate::{
    ApplyError, Document, EventRef, Id, Operation, Origin, Position, Selection, Text, Transaction,
    UndoGrouping, edit,
};
use std::sync::Arc;

pub const GROUPING_WINDOW_MS: i64 = 2000;

const NO_BREAK_SPACE: char = '\u{A0}';

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogEntry {
    pub event: EventRef,
    pub parents: Vec<EventRef>,
    pub transaction: Arc<Transaction>,
}

#[derive(Clone, Debug)]
struct UndoGroup {
    transactions: Vec<Arc<Transaction>>,
    selection_before: Option<Selection>,
    selection_after: Option<Selection>,
}

#[derive(Clone, Copy, Debug)]
struct OpenGroup {
    grouping: UndoGrouping,
    timestamp_ms: i64,
    caret: Position,
}

#[derive(Clone, Debug)]
pub struct History {
    document: Document,
    agent: Id,
    author: Id,
    next_sequence: u64,
    head: Option<EventRef>,
    log: Vec<LogEntry>,
    undo_groups: Vec<UndoGroup>,
    redo_groups: Vec<UndoGroup>,
    open_group: Option<OpenGroup>,
}

impl History {
    pub fn new(document: Document, agent: Id, author: Id) -> Self {
        Self::resume(document, agent, author, 0, None)
    }

    pub fn resume(
        document: Document,
        agent: Id,
        author: Id,
        next_sequence: u64,
        head: Option<EventRef>,
    ) -> Self {
        Self {
            document,
            agent,
            author,
            next_sequence,
            head,
            log: Vec::new(),
            undo_groups: Vec::new(),
            redo_groups: Vec::new(),
            open_group: None,
        }
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    pub fn agent(&self) -> Id {
        self.agent
    }

    pub fn next_sequence(&self) -> u64 {
        self.next_sequence
    }

    pub fn head(&self) -> Option<EventRef> {
        self.head
    }

    pub fn log(&self) -> &[LogEntry] {
        &self.log
    }

    pub fn take_log(&mut self) -> Vec<LogEntry> {
        std::mem::take(&mut self.log)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_groups.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_groups.is_empty()
    }

    pub fn break_undo_group(&mut self) {
        self.open_group = None;
    }

    pub fn commit(&mut self, transaction: Transaction) -> Result<Option<LogEntry>, ApplyError> {
        if transaction.is_empty() {
            return Ok(None);
        }
        let transaction = edit::settled(&self.document, transaction);
        let continues = self.continues_group(&transaction);
        let entry = self.record(transaction)?;
        let transaction = &entry.transaction;
        self.redo_groups.clear();
        match self.undo_groups.last_mut().filter(|_| continues) {
            Some(group) => {
                group.transactions.push(Arc::clone(transaction));
                group.selection_after = transaction.selection_after;
            }
            None => self.undo_groups.push(UndoGroup {
                transactions: vec![Arc::clone(transaction)],
                selection_before: transaction.selection_before,
                selection_after: transaction.selection_after,
            }),
        }
        self.open_group = transaction
            .selection_after
            .filter(|_| transaction.grouping != UndoGrouping::Separate)
            .map(|selection| OpenGroup {
                grouping: transaction.grouping,
                timestamp_ms: transaction.timestamp_ms,
                caret: selection.caret,
            });
        Ok(Some(entry))
    }

    pub fn undo(&mut self, timestamp_ms: i64) -> Result<Option<LogEntry>, ApplyError> {
        let Some(group) = self.undo_groups.last() else {
            return Ok(None);
        };
        let operations = group
            .transactions
            .iter()
            .rev()
            .flat_map(|transaction| transaction.inverted_operations())
            .collect();
        let transaction = Transaction {
            origin: Origin::Undo,
            timestamp_ms,
            selection_before: group.selection_after,
            selection_after: group.selection_before,
            ..Transaction::new(operations)
        };
        let entry = self.record(transaction)?;
        self.redo_groups.extend(self.undo_groups.pop());
        self.open_group = None;
        Ok(Some(entry))
    }

    pub fn redo(&mut self, timestamp_ms: i64) -> Result<Option<LogEntry>, ApplyError> {
        let Some(group) = self.redo_groups.last() else {
            return Ok(None);
        };
        let operations = group
            .transactions
            .iter()
            .flat_map(|transaction| transaction.operations.iter().cloned())
            .collect();
        let transaction = Transaction {
            origin: Origin::Redo,
            timestamp_ms,
            selection_before: group.selection_before,
            selection_after: group.selection_after,
            ..Transaction::new(operations)
        };
        let entry = self.record(transaction)?;
        self.undo_groups.extend(self.redo_groups.pop());
        self.open_group = None;
        Ok(Some(entry))
    }

    fn record(&mut self, mut transaction: Transaction) -> Result<LogEntry, ApplyError> {
        self.document = self.document.apply(&transaction)?;
        if transaction.author == Id::NIL {
            transaction.author = self.author;
        }
        let event = EventRef {
            agent: self.agent,
            sequence: self.next_sequence,
        };
        self.next_sequence += transaction.sequence_length();
        let entry = LogEntry {
            event,
            parents: self.head.replace(event).into_iter().collect(),
            transaction: Arc::new(transaction),
        };
        self.log.push(entry.clone());
        Ok(entry)
    }

    fn continues_group(&self, transaction: &Transaction) -> bool {
        let Some(open) = self.open_group else {
            return false;
        };
        let caret = transaction
            .selection_before
            .map(|selection| selection.caret);
        transaction.grouping == open.grouping
            && transaction.timestamp_ms - open.timestamp_ms <= GROUPING_WINDOW_MS
            && caret == Some(open.caret)
            && !(open.grouping == UndoGrouping::Typing && self.starts_a_word(transaction))
    }

    fn starts_a_word(&self, transaction: &Transaction) -> bool {
        let previous = self
            .undo_groups
            .last()
            .and_then(|group| group.transactions.last())
            .and_then(|transaction| transaction.operations.iter().rev().find_map(inserted_text))
            .and_then(|text| text.as_str().chars().next_back());
        let next = transaction
            .operations
            .iter()
            .find_map(inserted_text)
            .and_then(|text| text.as_str().chars().next());
        previous.is_some_and(is_space) && next.is_some_and(|next| !is_space(next))
    }
}

fn inserted_text(operation: &Operation) -> Option<&Text> {
    match operation {
        Operation::InsertText { text, .. } => Some(text),
        _ => None,
    }
}

fn is_space(character: char) -> bool {
    matches!(character, ' ' | '\t' | NO_BREAK_SPACE)
}
