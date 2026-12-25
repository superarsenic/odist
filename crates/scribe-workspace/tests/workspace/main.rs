#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod export_plan;
mod file_export;
mod folder;
mod panes;
mod pdf_export;
mod pictures;
mod project_path;
mod project_place;
#[path = "../../../scribe-pdf/tests/pdf/reader.rs"]
#[allow(dead_code)]
mod reader;
mod sample_project;

use scribe_workspace::ProjectPath;

fn path(text: &str) -> ProjectPath {
    ProjectPath::new(text).unwrap()
}
