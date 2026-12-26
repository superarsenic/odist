use super::saver::{Changed, Saver, StartSaving, save_with_a_writer};
use crate::platform::Folders;
use scribe_core::edit::{ChapterDetails, set_details};
use scribe_core::{Document, DocumentParts, EventRef, Id, Node, Position, Selection, Text};
use scribe_interchange::Asset;
use scribe_store::{
    DOCUMENT_EXTENSION, DocumentStore, Leftover, Pace, StoreError, documents_named_like,
};
use std::path::{Path, PathBuf};

const WORK_FOLDER: &str = "work";
const CHANGED_ELSEWHERE: &str = "it was changed somewhere else meanwhile";

pub struct Computer {
    pub folders: Box<dyn Folders>,
    start_saving: StartSaving,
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
    let paragraph = Node::paragraph(Text::plain(""));
    let parts = DocumentParts::in_order(Id::generate(), vec![paragraph]);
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

pub fn free_path(folder: &Path, name: &str) -> PathBuf {
    free_among(folder, name, "", |path| path.symlink_metadata().is_err())
}

pub fn free_chapter(folder: &Path, name: &str) -> PathBuf {
    free_among(folder, name, &format!(".{DOCUMENT_EXTENSION}"), |path| {
        documents_named_like(path).is_empty()
    })
}

fn free_among(folder: &Path, name: &str, ending: &str, is_free: impl Fn(&Path) -> bool) -> PathBuf {
    let numbered = (2..).map(|number| format!("{name} {number}{ending}"));
    let names = std::iter::once(format!("{name}{ending}")).chain(numbered);
    let mut paths = names.map(|name| folder.join(name));
    paths
        .find(|path| is_free(path))
        .unwrap_or_else(|| folder.join(name))
}
