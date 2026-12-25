use super::fields::{Problem, Read};
use scribe_core::encoding::{self, Unreadable};
use scribe_core::{Annotation, Node};
use serde_json::Value;

const UNKNOWN_FIELD: Problem = "it has a field that this build does not know";
const ID: (&str, Problem) = ("id", "its id cannot be read");
const KIND: (&str, Problem) = ("kind", "its kind cannot be read");
const PARENT: (&str, Problem) = ("parent", "its parent cannot be read");
const TEXT: (&str, Problem) = ("text", "its text cannot be read");
const NODE_PROBLEMS: [(&str, Problem); 9] = [
    ID,
    KIND,
    PARENT,
    ("style", "its style is unknown"),
    ("attributes", "its attributes cannot be read"),
    ("meta", "its metadata cannot be read"),
    ("annotations", "its annotations cannot be read"),
    TEXT,
    ("runs", "its formatting cannot be read"),
];
const ANNOTATION_PROBLEMS: [(&str, Problem); 7] = [
    ID,
    KIND,
    PARENT,
    ("author", "its author cannot be read"),
    ("created", "its time cannot be read"),
    TEXT,
    ("formerLook", "its former look cannot be read"),
];

pub fn read_node(value: Value) -> Read<Node> {
    if value.get("children").is_some() {
        return Err(UNKNOWN_FIELD);
    }
    encoding::node_from(value).map_err(|error| problem_of(&error, &NODE_PROBLEMS))
}

pub fn read_annotation(value: Value) -> Read<Annotation> {
    let read = encoding::annotation_from(value);
    read.map_err(|error| problem_of(&error, &ANNOTATION_PROBLEMS))
}

fn problem_of(error: &Unreadable, problems: &[(&str, Problem)]) -> Problem {
    let Some(field) = error.path().first() else {
        return "it is not an object";
    };
    let found = problems.iter().find(|(name, _)| name == field);
    found.map_or(UNKNOWN_FIELD, |(_, problem)| problem)
}
