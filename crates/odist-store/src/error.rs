use odist_core::StructureError;
use odist_core::encoding::Unreadable;
use rusqlite::ErrorCode;
use std::io::ErrorKind;
use thiserror::Error;

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum StoreError {
    #[error("the file does not exist")]
    Missing,
    #[error("a file with this name exists already")]
    AlreadyExists,
    #[error("the file is open in another window or program")]
    InUse,
    #[error("this is not an Odist document")]
    NotAnOdistFile,
    #[error("the file has the older format {0} and must be imported")]
    OlderFormat(u32),
    #[error("the file was made by a newer version of Odist (format {0})")]
    NewerFormat(u32),
    #[error("the chapter has the type \"{0}\", which this version does not know")]
    OtherType(String),
    #[error("the file is damaged or holds something this version cannot read: {0}")]
    Unreadable(String),
    #[error("a journal of changes lies beside the file, but it belongs to another state of it")]
    ForeignJournal,
    #[error("the file is write-protected")]
    ReadOnly,
    #[error("the disk is full")]
    DiskFull,
    #[error("the change belongs to another document than the file")]
    OtherDocument,
    #[error("the document changed, but its log does not say how")]
    ChangeWithoutLog,
    #[error("the changes are safe on this computer, but the folder cannot be updated: {0}")]
    NotPublished(String),
    #[error("the file cannot be reached: {0}")]
    Unreachable(String),
}

impl From<rusqlite::Error> for StoreError {
    fn from(error: rusqlite::Error) -> Self {
        let text = error.to_string();
        match error {
            rusqlite::Error::SqliteFailure(failure, _) => match failure.code {
                ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked => Self::InUse,
                ErrorCode::NotADatabase => Self::NotAnOdistFile,
                ErrorCode::ReadOnly => Self::ReadOnly,
                ErrorCode::DiskFull => Self::DiskFull,
                ErrorCode::DatabaseCorrupt | ErrorCode::Unknown => Self::Unreadable(text),
                _ => Self::Unreachable(text),
            },
            rusqlite::Error::FromSqlConversionFailure(..)
            | rusqlite::Error::InvalidColumnType(..)
            | rusqlite::Error::IntegralValueOutOfRange(..)
            | rusqlite::Error::Utf8Error(..)
            | rusqlite::Error::SqlInputError { .. }
            | rusqlite::Error::QueryReturnedNoRows => Self::Unreadable(text),
            _ => Self::Unreachable(text),
        }
    }
}

impl From<std::io::Error> for StoreError {
    fn from(error: std::io::Error) -> Self {
        match error.kind() {
            ErrorKind::NotFound => Self::Missing,
            ErrorKind::AlreadyExists => Self::AlreadyExists,
            ErrorKind::StorageFull => Self::DiskFull,
            _ => Self::Unreachable(error.to_string()),
        }
    }
}

impl From<Unreadable> for StoreError {
    fn from(error: Unreadable) -> Self {
        Self::Unreadable(error.to_string())
    }
}

impl From<StructureError> for StoreError {
    fn from(error: StructureError) -> Self {
        Self::Unreadable(error.to_string())
    }
}

impl From<serde_json::Error> for StoreError {
    fn from(error: serde_json::Error) -> Self {
        Self::Unreadable(error.to_string())
    }
}
