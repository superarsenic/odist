use odist_store::{
    AssetResult, Closed, CopyAs, CopyResult, DocumentStore, DocumentWriter, Pace, Publication,
    SaveStatus, StoreError, Unsaved,
};
use std::path::PathBuf;

pub trait Saver {
    fn save(&self, unsaved: Unsaved);
    fn save_now(&self);
    fn status(&self) -> SaveStatus;
    fn take_publications(&self) -> Vec<Publication>;
    fn request_asset(&self, id: &str, receive: Box<dyn FnOnce(AssetResult) + Send>);
    fn request_copy(
        &self,
        path: PathBuf,
        copy_as: CopyAs,
        receive: Box<dyn FnOnce(CopyResult) + Send>,
    );
    fn start_closing(&self);
    fn is_ready_to_close(&self) -> bool;
    fn close(self: Box<Self>) -> Closed;
}

pub type Changed = Box<dyn Fn() + Send + Sync>;
pub type StartSaving =
    Box<dyn Fn(DocumentStore, Changed) -> Result<Box<dyn Saver>, StoreError> + Send + Sync>;

pub fn save_with_a_writer(pace: Pace) -> StartSaving {
    Box::new(move |store, changed| Ok(Box::new(DocumentWriter::new(store, pace, changed)?)))
}

impl Saver for DocumentWriter {
    fn save(&self, unsaved: Unsaved) {
        Self::save(self, unsaved.document, unsaved.entries, unsaved.assets);
    }

    fn save_now(&self) {
        self.publish_now();
    }

    fn status(&self) -> SaveStatus {
        Self::status(self)
    }

    fn take_publications(&self) -> Vec<Publication> {
        Self::take_publications(self)
    }

    fn request_asset(&self, id: &str, receive: Box<dyn FnOnce(AssetResult) + Send>) {
        Self::request_asset(self, id, receive);
    }

    fn request_copy(
        &self,
        path: PathBuf,
        copy_as: CopyAs,
        receive: Box<dyn FnOnce(CopyResult) + Send>,
    ) {
        Self::request_copy(self, path, copy_as, receive);
    }

    fn start_closing(&self) {
        Self::start_closing(self);
    }

    fn is_ready_to_close(&self) -> bool {
        Self::is_ready_to_close(self)
    }

    fn close(self: Box<Self>) -> Closed {
        Self::close(*self)
    }
}
