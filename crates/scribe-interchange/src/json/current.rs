use super::fields::{Fields, Read};
use super::parts::{read_annotation, read_node};
use crate::ImportError;
use crate::budget::Budget;
use scribe_core::{Content, Document, DocumentParts, Id, Node};
use serde_json::Value;
use std::collections::HashSet;
use std::sync::Arc;

const NODES: ImportError = ImportError::DamagedPart("the list of nodes");
const ANNOTATIONS: ImportError = ImportError::DamagedPart("the list of annotations");

pub fn read(mut file: Fields, budget: &Budget) -> Result<Document, ImportError> {
    let id = file
        .id("id", "")
        .map_err(|_| ImportError::DamagedPart("the id"))?;
    let id = id.ok_or(ImportError::DamagedPart("the id"))?;
    let details = file.attributes("details", "");
    let details = details.map_err(|_| ImportError::DamagedPart("the list of details"))?;
    let nodes = file.list("nodes", "").map_err(|_| NODES)?.ok_or(NODES)?;
    let annotations = file.list("annotations", "").map_err(|_| ANNOTATIONS)?;
    file.end()
        .map_err(|_| ImportError::DamagedPart("a field that this build does not know"))?;
    let nodes: Result<Vec<Node>, ImportError> =
        numbered(nodes, budget, read_node, |number, problem| {
            ImportError::Block { number, problem }
        });
    let annotations = numbered(
        annotations.unwrap_or_default(),
        budget,
        read_annotation,
        |number, problem| ImportError::Annotation { number, problem },
    );
    let parts = DocumentParts {
        annotations: annotations?,
        details,
        ..DocumentParts::in_order(id, with_containers(nodes?))
    };
    budget.check()?;
    Ok(Document::from_parts(parts)?)
}

pub fn numbered<T>(
    values: Vec<Value>,
    budget: &Budget,
    read: impl Fn(Value) -> Read<T>,
    error: impl Fn(usize, &'static str) -> ImportError,
) -> Result<Vec<T>, ImportError> {
    let numbered = values.into_iter().zip(1..);
    numbered
        .map(|(value, number)| {
            budget.step()?;
            read(value).map_err(|problem| error(number, problem))
        })
        .collect()
}

fn with_containers(mut nodes: Vec<Node>) -> Vec<Node> {
    let parents: HashSet<Id> = nodes.iter().filter_map(|node| node.parent).collect();
    for node in &mut nodes {
        if node.content == Content::Leaf && parents.contains(&node.id) {
            node.content = Content::Children(Arc::default());
        }
    }
    nodes
}
