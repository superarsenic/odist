mod fields;
mod marks;
mod nodes;
mod operations;
mod unreadable;

pub use marks::{
    annotations_from, annotations_value, marks_from, marks_value, runs_value, text_from,
};
pub use nodes::{annotation_from, annotation_value, node_from, node_value};
pub use operations::{operations_from, operations_value};
pub use unreadable::Unreadable;

type Read<T> = Result<T, Unreadable>;
