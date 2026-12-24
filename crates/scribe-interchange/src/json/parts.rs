use super::fields::{Problem, Read};
use scribe_core::encoding::{self, Unreadable};
use scribe_core::{Annotation, Id, Node, NodeKind};
use serde_json::{Value, json};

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
    let smallest = json!({ "id": Id::NIL.to_string(), "kind": NodeKind::Paragraph.name() });
    read(value, &smallest, &NODE_PROBLEMS, encoding::node_from)
}

pub fn read_annotation(value: Value) -> Read<Annotation> {
    let id = Id::NIL.to_string();
    let smallest = json!({ "id": id, "kind": "comment", "author": id, "created": 0 });
    read(
        value,
        &smallest,
        &ANNOTATION_PROBLEMS,
        encoding::annotation_from,
    )
}

fn read<T>(
    value: Value,
    smallest: &Value,
    problems: &[(&str, Problem)],
    decode: impl Fn(Value) -> Result<T, Unreadable>,
) -> Read<T> {
    let kept = value.clone();
    decode(value).map_err(|_| problem_of(&kept, smallest, problems, |part| decode(part).is_ok()))
}

fn problem_of(
    value: &Value,
    smallest: &Value,
    problems: &[(&str, Problem)],
    is_readable: impl Fn(Value) -> bool,
) -> Problem {
    if !value.is_object() {
        return "it is not an object";
    }
    let is_damaged = |name: &str| {
        let Some(field) = value.get(name) else {
            return smallest.get(name).is_some();
        };
        let mut part = smallest.clone();
        part[name] = field.clone();
        if name == "runs"
            && let Some(text) = value.get("text")
        {
            part["text"] = text.clone();
        }
        !is_readable(part)
    };
    let found = problems.iter().find(|(name, _)| is_damaged(name));
    found.map_or(UNKNOWN_FIELD, |(_, problem)| problem)
}
