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
mod import;
mod journal_state;
mod loading;
mod log;
mod position_key;
mod project_file;
mod project_folder;
mod project_store;
mod project_text;
mod reading;
mod rescue;
mod saved_rows;
mod saving;
mod schema;
mod shared_folders;
mod sibling_keys;
mod sidecars;
mod work_folder_lock;
mod working_copy;
#[cfg(test)]
mod writer_faults;

pub use database::set_journals_aside;
pub use document_store::DocumentStore;
pub use document_writer::{
    AssetResult, Closed, CopyResult, DocumentWriter, Pace, SaveStatus, Unsaved,
};
pub use error::StoreError;
pub use import::{
    FormerImport, ImportedDocument, ImportedProject, LaterText, LeftOut, import_document,
    import_project, read_former_document,
};
pub use project_file::{
    FORMER_PROJECT_FILE_NAME, PROJECT_FILE_NAME, ProjectFile, last_good_settings, project_file_in,
    restore_last_good, set_settings_aside,
};
pub use project_folder::{
    DOCUMENT_EXTENSION, EntryKind, FORMER_DOCUMENT_EXTENSION, FolderEntry, documents_named_like,
    entries_of, is_document_name, move_document, without_document_ending,
};
pub use project_store::{ProjectPace, ProjectStatus, ProjectStore};
pub use project_text::{PROJECT_VERSION, SettingChanges, Settings, SettingsKind};
pub use reading::{read_document, read_with_pictures};
pub use rescue::{name_for_rescued, rescue_document};
pub use sanat_interchange::Asset;
pub use schema::{APPLICATION_ID, SCHEMA_VERSION};
pub use shared_folders::{
    Drive, DriveKind, Mount, SYNC_MARKERS, SystemFolders, Volumes, dropbox_roots, read_mount_table,
};
pub use sidecars::files_beside;
pub use working_copy::{
    Leftover, Publication, RecoveredFile, discard_working_copy, recover_working_copies,
    resolved_path,
};
