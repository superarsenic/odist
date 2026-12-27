use std::io;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum UpdateError {
    #[error("the release isn't signed by Sanat")]
    NotSigned,
    #[error("the description of the release cannot be read")]
    Unreadable,
    #[error("the release has no program for this system")]
    NoProgram,
    #[error("the downloaded program is not the one that was released")]
    Changed,
    #[error("the access key is not accepted")]
    WrongKey,
    #[error("there is no release that can be seen from here")]
    NothingToSee,
    #[error("GitHub refuses to answer for now")]
    Refused,
    #[error("GitHub cannot be reached: {0}")]
    Network(#[source] Box<ureq::Error>),
    #[error("the download broke off: {0}")]
    Download(#[source] io::Error),
    #[error("the download was stopped")]
    Stopped,
    #[error("the program cannot be replaced: {0}")]
    File(#[from] io::Error),
}
