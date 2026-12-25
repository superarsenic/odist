#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod export_plan;
mod folder;
mod panes;
mod pdf_export;
mod project_path;
#[path = "../../../scribe-pdf/tests/pdf/reader.rs"]
#[allow(dead_code)]
mod reader;

use scribe_workspace::ProjectPath;

fn path(text: &str) -> ProjectPath {
    ProjectPath::new(text).unwrap()
}
