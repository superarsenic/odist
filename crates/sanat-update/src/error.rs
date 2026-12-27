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
    #[error("the program cannot be replaced: {0}")]
    File(#[from] io::Error),
}
