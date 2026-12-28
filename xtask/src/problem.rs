use std::io;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum Problem {
    #[error("{0}")]
    Usage(&'static str),
    #[error("release packages are made on Windows, Linux and Macs with Apple silicon only")]
    System,
    #[error("{}: {error}", path.display())]
    File { path: PathBuf, error: io::Error },
    #[error("{command} cannot be started: {error}")]
    Start { command: String, error: io::Error },
    #[error("{0} failed")]
    Command(String),
    #[error("{0} gave something that cannot be read")]
    Output(&'static str),
    #[error("these have no licence text:\n  {}", .0.join("\n  "))]
    WithoutText(Vec<String>),
    #[error("the program cannot be read: {0}")]
    Program(#[from] object::read::Error),
    #[error(
        "the program needs libraries that not every system has:\n  {}",
        .0.join("\n  ")
    )]
    ForeignLibraries(Vec<String>),
    #[error("{0} names the home folder of this computer, which must not become public")]
    NamesHome(String),
    #[error("the folder holds none of the programs of a release")]
    EmptyRelease,
    #[error("CHANGELOG.md says nothing about this version")]
    NoNotes,
    #[error("GitHub reads {0} in CHANGELOG.md as the name of a person; put it between backticks")]
    NamesPerson(String),
}

pub fn at(path: &Path) -> impl FnOnce(io::Error) -> Problem {
    let path = path.to_owned();
    move |error| Problem::File { path, error }
}
