mod fields;
mod marks;
mod nodes;
mod operations;

pub use marks::{
    annotations_from, annotations_value, marks_from, marks_value, runs_value, text_from,
};
pub use nodes::{annotation_from, annotation_value, node_from, node_value};
pub use operations::{operations_from, operations_value};

use thiserror::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[error("{0} cannot be read")]
pub struct Unreadable(pub &'static str);

type Read<T> = Result<T, Unreadable>;
