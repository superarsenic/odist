use crate::sample::{at, between, block, document_of, texts};
use scribe_core::edit;
use scribe_core::{Document, Look, Marks, Node, Position, Selection, Transaction};

#[derive(Clone)]
pub struct Page {
    pub document: Document,
}

impl From<Document> for Page {
    fn from(document: Document) -> Self {
        Self { document }
    }
}

impl Page {
    pub fn of(texts: &[&str]) -> Self {
        document_of(texts).into()
    }

    pub fn caret(&self, index: usize, offset: u32) -> Selection {
        Selection::at(self.at(index, offset))
    }

    pub fn at(&self, index: usize, offset: u32) -> Position {
        at(&self.document, index, offset)
    }

    pub fn between(&self, from: (usize, u32), to: (usize, u32)) -> Selection {
        between(&self.document, from, to)
    }

    pub fn whole(&self, first: usize, last: usize) -> Selection {
        self.between((first, 0), (last, self.block(last).text_length()))
    }

    pub fn block(&self, index: usize) -> &Node {
        block(&self.document, index)
    }

    pub fn texts(&self) -> Vec<&str> {
        texts(&self.document)
    }

    pub fn runs(&self, index: usize) -> Vec<(u32, Marks)> {
        let text = self.block(index).text().unwrap();
        text.runs()
            .iter()
            .map(|run| (run.length, run.marks.clone()))
            .collect()
    }

    pub fn looks(&self, index: usize) -> Vec<(u32, Look)> {
        self.runs(index)
            .into_iter()
            .map(|(length, marks)| (length, marks.look))
            .collect()
    }

    pub fn change(&mut self, change: impl FnOnce(&Document) -> Transaction) -> Selection {
        let transaction = edit::settled(&self.document, change(&self.document));
        let changed = self.document.apply(&transaction).unwrap();
        assert_eq!(changed.validate(), Ok(()));
        let back = Transaction::new(transaction.inverted_operations().collect());
        assert_eq!(changed.apply(&back).as_ref(), Ok(&self.document));
        let after = transaction.selection_after.unwrap();
        assert!(changed.holds_selection(after));
        self.document = changed;
        after
    }

    pub fn after(&self, edit: impl FnOnce(&Document) -> Transaction) -> Self {
        let mut page = self.clone();
        page.change(edit);
        page
    }

    pub fn assert_unchanged_by(&self, edit: impl FnOnce(&Document) -> Transaction) {
        assert!(edit(&self.document).is_empty());
    }
}
