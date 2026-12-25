#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod panes;
mod project_path;

use scribe_workspace::ProjectPath;

fn path(text: &str) -> ProjectPath {
    ProjectPath::new(text).unwrap()
}
