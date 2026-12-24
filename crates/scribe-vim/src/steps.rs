use scribe_core::{Document, Position, Selection, Transaction};

pub struct Steps {
    document: Document,
    combined: Option<Transaction>,
}

impl Steps {
    pub fn from(document: &Document) -> Self {
        Self {
            document: document.clone(),
            combined: None,
        }
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    pub fn caret(&self) -> Option<Position> {
        let after = self.combined.as_ref()?.selection_after?;
        Some(after.caret)
    }

    pub fn take(&mut self, edit: impl FnOnce(&Document) -> Transaction) -> bool {
        let next = edit(&self.document);
        let Ok(document) = self.document.apply(&next) else {
            return false;
        };
        self.document = document;
        self.combined = Some(match self.combined.take() {
            Some(combined) => combined.followed_by(next),
            None => next,
        });
        true
    }

    pub fn selecting(self, before: Selection, after: Selection) -> Option<Transaction> {
        let combined = self.combined?;
        let is_kept = self.document.holds_selection(after);
        Some(Transaction {
            selection_before: Some(before),
            selection_after: is_kept.then_some(after).or(combined.selection_after),
            ..combined
        })
    }
}
