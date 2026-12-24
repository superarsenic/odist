mod check;
mod claim;
#[cfg(test)]
mod copy_faults;
mod database;
mod document_store;
mod document_writer;
mod error;
#[cfg(test)]
mod faults;
mod files;
mod journal_state;
mod loading;
mod log;
mod position_key;
mod saved_rows;
mod saving;
mod schema;
mod shared_folders;
mod sibling_keys;
mod sidecars;
mod working_copy;
#[cfg(test)]
mod writer_faults;

pub use database::set_journals_aside;
pub use document_store::DocumentStore;
pub use document_writer::{
    AssetResult, Closed, CopyResult, DocumentWriter, Pace, SaveStatus, Unsaved,
};
pub use error::StoreError;
pub use schema::{APPLICATION_ID, SCHEMA_VERSION};
pub use scribe_interchange::Asset;
pub use shared_folders::{
    Drive, DriveKind, Mount, SYNC_MARKERS, SystemFolders, Volumes, dropbox_roots, read_mount_table,
};
pub use working_copy::{
    Leftover, Publication, RecoveredFile, discard_working_copy, recover_working_copies,
    resolved_path,
};
