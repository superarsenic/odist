use odist_core::{ApplyError, Document, EventRef, History, LogEntry, Reviewer, Transaction};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};
use std::sync::Arc;

struct Step {
    document: Document,
    revision: u64,
    transaction: Arc<Transaction>,
}

type Inbox = RefCell<VecDeque<Step>>;

struct Shared {
    history: History,
    readers: Vec<Weak<Inbox>>,
}

pub struct Manuscript {
    shared: Rc<RefCell<Shared>>,
    inbox: Rc<Inbox>,
    document: Document,
    revision: u64,
}

impl Manuscript {
    pub fn new(history: History) -> Self {
        let inbox = Rc::default();
        Self {
            document: history.document().clone(),
            revision: history.next_sequence(),
            shared: Rc::new(RefCell::new(Shared {
                history,
                readers: vec![Rc::downgrade(&inbox)],
            })),
            inbox,
        }
    }

    #[must_use]
    pub fn for_another_view(&self) -> Self {
        let inbox = Rc::default();
        let mut shared = self.shared.borrow_mut();
        shared.readers.push(Rc::downgrade(&inbox));
        Self {
            shared: Rc::clone(&self.shared),
            inbox,
            document: shared.history.document().clone(),
            revision: shared.history.next_sequence(),
        }
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    pub fn set_reviewer(&mut self, reviewer: Option<Arc<Reviewer>>) {
        self.document = self.document.clone().written_by(reviewer.clone());
        self.shared.borrow_mut().history.set_reviewer(reviewer);
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn head(&self) -> Option<EventRef> {
        self.shared.borrow().history.head()
    }

    pub fn has_log(&self) -> bool {
        !self.shared.borrow().history.log().is_empty()
    }

    pub fn log(&self) -> Vec<LogEntry> {
        self.shared.borrow().history.log().to_vec()
    }

    pub fn take_log(&self) -> Vec<LogEntry> {
        self.shared.borrow_mut().history.take_log()
    }

    pub fn can_undo(&self) -> bool {
        self.shared.borrow().history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.shared.borrow().history.can_redo()
    }

    pub fn break_undo_group(&self) {
        self.shared.borrow_mut().history.break_undo_group();
    }

    pub fn begin_undo_step(&self) {
        self.shared.borrow_mut().history.begin_undo_step();
    }

    pub fn end_undo_step(&self) {
        self.shared.borrow_mut().history.end_undo_step();
    }

    pub fn has_news(&self) -> bool {
        !self.inbox.borrow().is_empty()
    }

    pub fn follow_next(&mut self) -> Option<Arc<Transaction>> {
        let step = self.inbox.borrow_mut().pop_front()?;
        self.document = step.document;
        self.revision = step.revision;
        Some(step.transaction)
    }

    pub fn change(
        &mut self,
        change: impl FnOnce(&mut History) -> Result<Option<LogEntry>, ApplyError>,
    ) -> Result<Option<Arc<Transaction>>, ApplyError> {
        let mut shared = self.shared.borrow_mut();
        let Some(LogEntry { transaction, .. }) = change(&mut shared.history)? else {
            return Ok(None);
        };
        self.document = shared.history.document().clone();
        self.revision = shared.history.next_sequence();
        shared.readers.retain(|reader| reader.strong_count() > 0);
        let readers = shared.readers.iter().filter_map(Weak::upgrade);
        for reader in readers.filter(|reader| !Rc::ptr_eq(reader, &self.inbox)) {
            reader.borrow_mut().push_back(Step {
                document: self.document.clone(),
                revision: self.revision,
                transaction: Arc::clone(&transaction),
            });
        }
        Ok(Some(transaction))
    }
}
