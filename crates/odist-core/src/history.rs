use crate::{
    Annotation, ApplyError, Document, EventRef, Id, Operation, Origin, Position, Reviewer,
    Selection, Text, Transaction, UndoGrouping, edit,
};
use std::sync::Arc;

pub const GROUPING_WINDOW_MS: i64 = 2000;

const NO_BREAK_SPACE: char = '\u{A0}';

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UndoStep {
    Starts,
    Continues,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogEntry {
    pub event: EventRef,
    pub parents: Vec<EventRef>,
    pub transaction: Arc<Transaction>,
    pub step: Option<UndoStep>,
}

#[derive(Clone, Debug)]
struct UndoGroup {
    transactions: Vec<Arc<Transaction>>,
    selection_before: Option<Selection>,
    selection_after: Option<Selection>,
}

impl UndoGroup {
    fn of(transaction: &Arc<Transaction>) -> Self {
        Self {
            transactions: vec![Arc::clone(transaction)],
            selection_before: transaction.selection_before,
            selection_after: transaction.selection_after,
        }
    }

    fn undone_by(undo: &Transaction) -> Self {
        Self::of(&Arc::new(Transaction {
            selection_before: undo.selection_after,
            selection_after: undo.selection_before,
            ..Transaction::new(undo.inverted_operations().collect())
        }))
    }

    fn undoing(&self) -> Vec<Operation> {
        let transactions = self.transactions.iter().rev();
        transactions
            .flat_map(|transaction| transaction.inverted_operations())
            .collect()
    }

    fn redoing(&self) -> Vec<Operation> {
        let transactions = self.transactions.iter();
        transactions
            .flat_map(|transaction| transaction.operations.iter().cloned())
            .collect()
    }
}

fn keep_what_applies(
    document: &Document,
    groups: &mut Vec<UndoGroup>,
    operations: impl Fn(&UndoGroup) -> Vec<Operation>,
) {
    let mut document = document.clone();
    let mut kept = 0;
    for group in groups.iter().rev() {
        match document.apply(&Transaction::new(operations(group))) {
            Ok(next) => document = next,
            Err(_) => break,
        }
        kept += 1;
    }
    groups.drain(..groups.len() - kept);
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
    joined: Option<UndoStep>,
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
            joined: None,
        }
    }

    #[must_use]
    pub fn remembering(mut self, recent: &[LogEntry]) -> Self {
        for entry in recent {
            self.remember(entry);
        }
        keep_what_applies(&self.document, &mut self.undo_groups, UndoGroup::undoing);
        keep_what_applies(&self.document, &mut self.redo_groups, UndoGroup::redoing);
        self
    }

    fn remember(&mut self, entry: &LogEntry) {
        let transaction = &entry.transaction;
        let Some(step) = entry.step else {
            self.undo_groups.clear();
            self.redo_groups.clear();
            return;
        };
        match transaction.origin {
            Origin::Undo => {
                let undone = self.undo_groups.pop();
                let undone = undone.unwrap_or_else(|| UndoGroup::undone_by(transaction));
                self.redo_groups.push(undone);
            }
            Origin::Redo => {
                let redone = self.redo_groups.pop();
                let redone = redone.unwrap_or_else(|| UndoGroup::of(transaction));
                self.undo_groups.push(redone);
            }
            _ => self.add_to_undo(transaction, step),
        }
    }

    fn add_to_undo(&mut self, transaction: &Arc<Transaction>, step: UndoStep) {
        self.redo_groups.clear();
        let last = self.undo_groups.last_mut();
        match last.filter(|_| step == UndoStep::Continues) {
            Some(group) => {
                group.transactions.push(Arc::clone(transaction));
                group.selection_after = transaction.selection_after;
            }
            None => self.undo_groups.push(UndoGroup::of(transaction)),
        }
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    pub fn set_reviewer(&mut self, reviewer: Option<Arc<Reviewer>>) {
        self.document = self.document.clone().written_by(reviewer);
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

    pub fn begin_undo_step(&mut self) {
        self.open_group = None;
        self.joined = Some(UndoStep::Starts);
    }

    pub fn end_undo_step(&mut self) {
        self.open_group = None;
        self.joined = None;
    }

    pub fn commit(&mut self, transaction: Transaction) -> Result<Option<LogEntry>, ApplyError> {
        if transaction.is_empty() {
            return Ok(None);
        }
        let transaction = edit::settled(&self.document, dated(transaction));
        let step = match self.joined {
            Some(step) => step,
            None if self.continues_group(&transaction) => UndoStep::Continues,
            None => UndoStep::Starts,
        };
        let entry = self.record(transaction, step)?;
        self.joined = self.joined.map(|_| UndoStep::Continues);
        let transaction = &entry.transaction;
        self.add_to_undo(transaction, step);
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
        let transaction = Transaction {
            origin: Origin::Undo,
            timestamp_ms,
            selection_before: group.selection_after,
            selection_after: group.selection_before,
            ..Transaction::new(group.undoing())
        };
        let entry = self.record(transaction, UndoStep::Starts)?;
        self.redo_groups.extend(self.undo_groups.pop());
        self.open_group = None;
        self.joined = self.joined.map(|_| UndoStep::Starts);
        Ok(Some(entry))
    }

    pub fn redo(&mut self, timestamp_ms: i64) -> Result<Option<LogEntry>, ApplyError> {
        let Some(group) = self.redo_groups.last() else {
            return Ok(None);
        };
        let transaction = Transaction {
            origin: Origin::Redo,
            timestamp_ms,
            selection_before: group.selection_before,
            selection_after: group.selection_after,
            ..Transaction::new(group.redoing())
        };
        let entry = self.record(transaction, UndoStep::Starts)?;
        self.undo_groups.extend(self.redo_groups.pop());
        self.open_group = None;
        self.joined = self.joined.map(|_| UndoStep::Starts);
        Ok(Some(entry))
    }

    fn record(
        &mut self,
        mut transaction: Transaction,
        step: UndoStep,
    ) -> Result<LogEntry, ApplyError> {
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
            step: Some(step),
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

fn dated(mut transaction: Transaction) -> Transaction {
    for operation in &mut transaction.operations {
        if let Operation::InsertAnnotation(record) = operation
            && &*record.kind == edit::CHANGE
            && record.created_ms == 0
        {
            *record = Arc::new(Annotation {
                created_ms: transaction.timestamp_ms,
                ..Annotation::clone(record)
            });
        }
    }
    transaction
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
