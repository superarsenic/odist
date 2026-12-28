mod listing;
mod resolving;
mod writing;

pub use listing::{Change, ChangeKind, change_at, changes, has_changes};
pub use resolving::{accepted, changes_in, resolve_changes};
pub(super) use writing::Writer;

use super::builder::Builder;
use crate::{Annotation, Document, Reviewer, Selection, Transaction};
use serde_json::Value;
use std::sync::Arc;

pub const CHANGE: &str = "change";

pub const TRACKED: &str = "trackChanges";
const AUTHOR_NAME: &str = "authorName";

pub(super) fn is_change(record: &Annotation) -> bool {
    &*record.kind == CHANGE
}

pub fn is_tracked(document: &Document) -> bool {
    document.details().get(TRACKED).and_then(Value::as_bool) == Some(true)
}

pub fn track_changes(document: &Document, selection: Selection, is_on: bool) -> Transaction {
    let mut builder = Builder::new(document, selection);
    builder.set_detail(TRACKED, is_on.then(|| is_on.into()));
    builder.finish_keeping_selection()
}

fn reviewer_of(document: &Document) -> Option<Arc<Reviewer>> {
    let reviewer = document.reviewer.as_ref();
    reviewer.filter(|_| is_tracked(document)).cloned()
}
