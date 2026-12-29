#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod chapter_import;
mod chapter_tree;
mod computer_settings;
mod export_plan;
mod extensions;
mod file_export;
mod folder;
mod known_projects;
mod office_export;
mod panes;
mod pdf_export;
mod pictures;
mod preferences;
mod preferences_file;
mod project_path;
mod project_place;
mod project_template;
#[path = "../../../odist-pdf/tests/pdf/reader.rs"]
#[allow(dead_code)]
mod reader;
mod recent_commands;
mod sample_project;
mod vault_import;

use odist_workspace::ProjectPath;

fn path(text: &str) -> ProjectPath {
    ProjectPath::new(text).unwrap()
}
