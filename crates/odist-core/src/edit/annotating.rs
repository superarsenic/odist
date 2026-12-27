use super::builder::Builder;
use crate::{
    Annotation, AnnotationMark, AnnotationRole, AnnotationSet, CharOffset, Document, Id, MarkRun,
    Marks, Node, Operation, Selection, Text, Transaction,
};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub fn annotate(
    document: &Document,
    selection: Selection,
    annotation: &Annotation,
    role: AnnotationRole,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let spans = document.selected_spans(selection);
    let is_new = document.annotation(annotation.id).is_none();
    if spans.is_empty() || !is_new || !annotation.is_valid() {
        return builder.finish_keeping_selection();
    }
    let mark = AnnotationMark {
        annotation: annotation.id,
        role,
    };
    let covers_text = spans.iter().any(|span| !span.is_empty());
    builder.push(Operation::InsertAnnotation(Arc::new(annotation.clone())));
    for span in spans {
        let is_unknown = document
            .node(span.node)
            .is_some_and(|node| node.is_unknown());
        if !span.is_empty() {
            builder.change_marks(span.node, span.from, span.to, |marks| Marks {
                annotations: marks.annotations.with(mark),
                ..marks.clone()
            });
        } else if !covers_text || is_unknown {
            builder.add_annotations(span.node, &AnnotationSet::from_iter([mark]));
        }
    }
    builder.finish_keeping_selection()
}

pub(super) fn unmark(builder: &mut Builder, annotation: Id) {
    let nodes = builder.document().nodes.values();
    let marked = nodes.filter(|node| ids_in_node(node).any(|id| id == annotation));
    let marked: Vec<Arc<Node>> = marked.cloned().collect();
    for node in marked {
        builder.set_annotations(node.id, node.annotations.without(annotation));
        let end = CharOffset(node.text_length());
        builder.change_marks(node.id, CharOffset(0), end, |marks| Marks {
            annotations: marks.annotations.without(annotation),
            ..marks.clone()
        });
    }
}

pub(super) fn released_annotations(operations: &[Operation]) -> HashSet<Id> {
    let mut released = HashSet::new();
    for operation in operations {
        match operation {
            Operation::DeleteText { text, .. } => released.extend(ids_in_runs(text.runs())),
            Operation::RemoveNode { node, .. } => released.extend(ids_in_node(node)),
            Operation::FormatText { from, to, .. } => {
                let kept: HashSet<Id> = ids_in_runs(to).collect();
                released.extend(ids_in_runs(from).filter(|id| !kept.contains(id)));
            }
            Operation::SetNodeAnnotations { from, to, .. } => {
                released.extend(ids_in(from).filter(|id| !to.holds(*id)));
            }
            _ => {}
        }
    }
    released
}

pub(super) fn remove_lost_records(builder: &mut Builder, mut released: HashSet<Id>) {
    let document = builder.document();
    released.retain(|id| {
        let record = document.annotation(*id);
        record.is_some_and(|record| record.parent.is_none())
    });
    let touched = builder.changed_nodes().filter_map(|id| document.node(id));
    for node in touched.chain(document.nodes.values()) {
        if released.is_empty() {
            return;
        }
        for id in ids_in_node(node) {
            released.remove(&id);
        }
    }
    for record in with_replies(document, released) {
        builder.push(Operation::RemoveAnnotation(record));
    }
}

pub(super) fn with_replies(document: &Document, removed: HashSet<Id>) -> Vec<Arc<Annotation>> {
    if removed.is_empty() {
        return Vec::new();
    }
    let mut replies: HashMap<Id, Vec<&Arc<Annotation>>> = HashMap::new();
    for record in document.annotations() {
        if let Some(parent) = record.parent {
            replies.entry(parent).or_default().push(record);
        }
    }
    let mut open: Vec<&Arc<Annotation>> = removed
        .iter()
        .filter_map(|id| document.annotation(*id))
        .collect();
    let mut seen = removed;
    let mut records = Vec::new();
    while let Some(record) = open.pop() {
        records.push(Arc::clone(record));
        for reply in replies.remove(&record.id).unwrap_or_default() {
            if seen.insert(reply.id) {
                open.push(reply);
            }
        }
    }
    records.sort_by_key(|record| record.id);
    records
}

fn ids_in(annotations: &AnnotationSet) -> impl Iterator<Item = Id> {
    annotations.iter().map(|mark| mark.annotation)
}

fn ids_in_runs(runs: &[MarkRun]) -> impl Iterator<Item = Id> {
    runs.iter().flat_map(|run| ids_in(&run.marks.annotations))
}

fn ids_in_node(node: &Node) -> impl Iterator<Item = Id> {
    let runs = node.text().map_or(&[][..], Text::runs);
    ids_in(&node.annotations).chain(ids_in_runs(runs))
}
