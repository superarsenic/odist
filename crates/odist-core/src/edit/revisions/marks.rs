use super::place::RevisedPlace;
use super::record::{REVISIONS, Record};
use crate::edit::annotating::{remove_lost_records, with_replies};
use crate::edit::builder::Builder;
use crate::edit::tracking::is_change;
use crate::encoding::{annotation_from, annotation_value, annotations_from, annotations_value};
use crate::{Annotation, AnnotationSet, CharOffset, Document, Id, Marks, Operation, Selection};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::Arc;

const RECORDS: &str = "records";
const PLACES: &str = "places";
const NODE: &str = "node";
const FROM: &str = "from";
const TO: &str = "to";
const MARKS: &str = "marks";

struct Stretch {
    node: Id,
    from: u32,
    to: u32,
    is_whole: bool,
}

pub(super) fn kept_marks(document: &Document, place: &RevisedPlace) -> Option<Value> {
    marks_of(document, place, &|record| &*record.kind != REVISIONS)
}

pub(super) fn kept_changes(document: &Document, place: &RevisedPlace) -> Option<Value> {
    marks_of(document, place, &is_change)
}

pub fn hides_changes(document: &Document) -> bool {
    let records = document.annotations().filter_map(|known| Record::of(known));
    let mut hidden = records
        .flat_map(|record| record.revisions)
        .filter_map(|revision| revision.marks);
    hidden.any(|marks| {
        let records = marks.get(RECORDS).and_then(Value::as_array);
        let mut records = records.into_iter().flatten();
        records.any(|record| annotation_from(record.clone()).is_ok_and(|record| is_change(&record)))
    })
}

fn marks_of(
    document: &Document,
    place: &RevisedPlace,
    is_wanted: &dyn Fn(&Annotation) -> bool,
) -> Option<Value> {
    let is_kept = |id: Id| {
        let record = document.annotation(id);
        record.is_some_and(|record| is_wanted(record))
    };
    let kept = |marks: &AnnotationSet| -> AnnotationSet {
        let marks = marks.iter().copied();
        marks.filter(|mark| is_kept(mark.annotation)).collect()
    };
    let mut places = Vec::new();
    let mut inside: HashSet<Id> = HashSet::new();
    let stretches = stretches(document, place);
    for (index, stretch) in stretches.iter().enumerate() {
        let Some(node) = document.node(stretch.node) else {
            continue;
        };
        if stretch.is_whole {
            let marks = kept(&node.annotations);
            if let Some(value) = annotations_value(&marks) {
                inside.extend(marks.iter().map(|mark| mark.annotation));
                places.push(json!({ NODE: index, MARKS: value }));
            }
        }
        for (from, to, marks) in marked_runs(document, stretch.node) {
            let (from, to) = (from.max(stretch.from), to.min(stretch.to));
            let marks = kept(marks);
            if from < to
                && let Some(value) = annotations_value(&marks)
            {
                inside.extend(marks.iter().map(|mark| mark.annotation));
                let (from, to) = (from - stretch.from, to - stretch.from);
                places.push(json!({ NODE: index, FROM: from, TO: to, MARKS: value }));
            }
        }
    }
    if places.is_empty() {
        return None;
    }
    for id in marked_outside(document, &stretches) {
        let record = document.annotation(id);
        if !record.is_some_and(|record| is_change(record)) {
            inside.remove(&id);
        }
    }
    let records = with_replies(document, inside);
    let records: Vec<Value> = records
        .iter()
        .map(|record| annotation_value(record))
        .collect();
    Some(json!({ RECORDS: records, PLACES: places }))
}

pub(super) fn restore_marks(builder: &mut Builder, place: &RevisedPlace, kept: &Value) {
    let list = |name: &str| {
        kept.get(name)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
    };
    let mut restored = HashSet::new();
    for record in list(RECORDS) {
        if let Ok(record) = annotation_from(record.clone())
            && builder.document().annotation(record.id).is_none()
        {
            if record.parent.is_none() {
                restored.insert(record.id);
            }
            builder.push(Operation::InsertAnnotation(Arc::new(record)));
        }
    }
    let stretches = stretches(builder.document(), place);
    for mark in list(PLACES) {
        let number = |name: &str| u32::try_from(mark.get(name)?.as_u64()?).ok();
        let stretch = number(NODE).and_then(|index| stretches.get(index as usize));
        let marks = annotations_from(mark.get(MARKS).cloned()).ok();
        let (Some(stretch), Some(marks)) = (stretch, marks) else {
            continue;
        };
        let document = builder.document();
        let known = marks.iter().copied();
        let known = known.filter(|mark| {
            let record = document.annotation(mark.annotation);
            record.is_some_and(|record| record.parent.is_none())
        });
        let marks: AnnotationSet = known.collect();
        match number(FROM).zip(number(TO)) {
            None => builder.add_annotations(stretch.node, &marks),
            Some((from, to)) => {
                let from = stretch.from.saturating_add(from);
                let to = stretch.from.saturating_add(to).min(stretch.to);
                if from < to {
                    let (from, to) = (CharOffset(from), CharOffset(to));
                    builder.change_marks(stretch.node, from, to, |own| Marks {
                        annotations: own.annotations.united_with(&marks),
                        ..own.clone()
                    });
                }
            }
        }
    }
    remove_lost_records(builder, restored);
}

fn stretches(document: &Document, place: &RevisedPlace) -> Vec<Stretch> {
    let mut found = match place {
        RevisedPlace::Blocks(blocks) => whole_nodes(document, blocks),
        RevisedPlace::Text { start, end } => {
            let selection = Selection {
                anchor: *start,
                caret: *end,
            };
            let spans = document.selected_spans(selection).into_iter();
            spans
                .map(|span| Stretch {
                    node: span.node,
                    from: span.from.0,
                    to: span.to.0,
                    is_whole: false,
                })
                .collect()
        }
    };
    let notes: Vec<Id> = found
        .iter()
        .filter_map(|stretch| Some((stretch, document.node(stretch.node)?)))
        .flat_map(|(stretch, node)| {
            let marks = node.footnote_marks();
            marks
                .filter(|(_, place)| (stretch.from..stretch.to).contains(&place.offset.0))
                .map(|(note, _)| note)
        })
        .collect();
    found.extend(whole_nodes(document, &notes));
    found
}

fn whole_nodes(document: &Document, roots: &[Id]) -> Vec<Stretch> {
    let mut found = Vec::new();
    let mut open: Vec<Id> = roots.iter().rev().copied().collect();
    while let Some(id) = open.pop() {
        if let Some(node) = document.node(id) {
            found.push(Stretch {
                node: id,
                from: 0,
                to: node.text_length(),
                is_whole: true,
            });
            open.extend(node.children().iter().rev().copied());
        }
    }
    found
}

fn marked_runs(document: &Document, node: Id) -> impl Iterator<Item = (u32, u32, &AnnotationSet)> {
    let text = document.node(node).and_then(|node| node.text());
    let runs = text.into_iter().flat_map(|text| text.runs());
    runs.scan(0, |start, run| {
        let from = *start;
        *start += run.length;
        Some((from, *start, &run.marks.annotations))
    })
}

fn marked_outside(document: &Document, inside: &[Stretch]) -> HashSet<Id> {
    let mut found = HashSet::new();
    for node in document.nodes.values() {
        let stretch = inside.iter().find(|stretch| stretch.node == node.id);
        if !stretch.is_some_and(|stretch| stretch.is_whole) {
            found.extend(node.annotations.iter().map(|mark| mark.annotation));
        }
        for (from, to, marks) in marked_runs(document, node.id) {
            let is_covered =
                stretch.is_some_and(|stretch| stretch.from <= from && to <= stretch.to);
            if !is_covered {
                found.extend(marks.iter().map(|mark| mark.annotation));
            }
        }
    }
    found
}
