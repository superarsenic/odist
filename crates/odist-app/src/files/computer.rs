use super::saver::{Changed, Saver, StartSaving, save_with_a_writer};
use super::settings::SharedSettings;
use crate::platform::Folders;
use odist_core::edit::{ChapterDetails, set_details};
use odist_core::{Document, DocumentParts, EventRef, Id, Node, Position, Selection, Text};
use odist_interchange::Asset;
use odist_store::{DOCUMENT_EXTENSION, DocumentStore, Leftover, Pace, StoreError};
use std::path::{Path, PathBuf};

const WORK_FOLDER: &str = "work";
const CHANGED_ELSEWHERE: &str = "it was changed somewhere else meanwhile";

pub struct Computer {
    pub folders: Box<dyn Folders>,
    start_saving: StartSaving,
    pub(super) settings: SharedSettings,
}

pub struct Opened {
    pub store: DocumentStore,
    pub notes: OpeningNotes,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OpeningNotes {
    pub was_left_open: bool,
    pub is_journal_missing: bool,
    pub is_read_only: bool,
    pub leftover: Leftover,
}

impl Computer {
    pub fn new(folders: impl Folders + 'static) -> Self {
        Self::with_saver(folders, save_with_a_writer(Pace::default()))
    }

    pub fn with_saver(folders: impl Folders + 'static, start_saving: StartSaving) -> Self {
        Self {
            folders: Box::new(folders),
            start_saving,
            settings: SharedSettings::default(),
        }
    }

    pub fn work_folder(&self) -> PathBuf {
        self.folders.data().join(WORK_FOLDER)
    }

    pub fn start_saving(
        &self,
        store: DocumentStore,
        changed: Changed,
    ) -> Result<Box<dyn Saver>, StoreError> {
        (self.start_saving)(store, changed)
    }

    pub fn open(&self, path: &Path) -> Result<Opened, StoreError> {
        let store = if self.folders.is_shared(path) {
            DocumentStore::open_through_copy(path, &self.work_folder())
        } else {
            DocumentStore::open(path)
        }?;
        Ok(Opened {
            notes: OpeningNotes {
                was_left_open: store.was_left_open(),
                is_journal_missing: store.is_journal_missing(),
                is_read_only: store.is_read_only(),
                leftover: store.leftover().clone(),
            },
            store,
        })
    }

    pub fn open_after(
        &self,
        path: &Path,
        head: Option<EventRef>,
    ) -> Result<DocumentStore, StoreError> {
        let store = self.open(path)?.store;
        if store.head() == head {
            Ok(store)
        } else {
            Err(StoreError::Unreachable(CHANGED_ELSEWHERE.to_owned()))
        }
    }

    pub fn create(
        &self,
        path: &Path,
        document: &Document,
        assets: &[Asset],
    ) -> Result<DocumentStore, StoreError> {
        if self.folders.is_shared(path) {
            DocumentStore::create_through_copy(path, &self.work_folder(), document, assets)
        } else {
            DocumentStore::create(path, document, assets)
        }
    }
}

pub fn blank_document(author: &str) -> Result<Document, StoreError> {
    document_of(vec![Node::paragraph(Text::plain(""))], author)
}

pub fn document_of(nodes: Vec<Node>, author: &str) -> Result<Document, StoreError> {
    let parts = DocumentParts::in_order(Id::generate(), nodes);
    let document = Document::from_parts(parts)?;
    let details = ChapterDetails {
        author: author.to_owned(),
        ..ChapterDetails::default()
    };
    let start = Selection::at(Position::new(Id::NIL, 0));
    let named = set_details(&document, start, &details).ok();
    let named = named.and_then(|edit| document.apply(&edit).ok());
    Ok(named.unwrap_or(document))
}

pub fn free_chapter(folder: &Path, name: &str) -> PathBuf {
    let first = folder.join(format!("{name}.{DOCUMENT_EXTENSION}"));
    let numbered = (2..).map(|number| folder.join(format!("{name} {number}.{DOCUMENT_EXTENSION}")));
    let mut paths = std::iter::once(first.clone()).chain(numbered);
    paths
        .find(|path| path.symlink_metadata().is_err())
        .unwrap_or(first)
}
