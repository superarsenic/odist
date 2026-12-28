use super::comments::Authors;
use crate::office::tree::Element;
use odist_core::edit::CHANGE;
use odist_core::{Annotation, AnnotationMark, AnnotationRole, Id, Marks, Node, NodeKind, Text};
use std::collections::HashMap;
use std::sync::Arc;

pub struct Changes {
    authors: Authors,
    records: Vec<Annotation>,
    going_on: Vec<(AnnotationRole, usize)>,
    pub open: Vec<AnnotationMark>,
}

impl Changes {
    pub fn new(authors: Authors) -> Self {
        Self {
            authors,
            records: Vec::new(),
            going_on: Vec::new(),
            open: Vec::new(),
        }
    }

    pub fn mark(
        &mut self,
        element: &Element,
        role: AnnotationRole,
        former: Option<Marks>,
    ) -> AnnotationMark {
        let record = Annotation {
            former_look: former.map(Arc::new),
            ..self.authors.record(CHANGE, element)
        };
        let same = self.going_on.iter().find(|(known, index)| {
            let known_record = self.records.get(*index);
            *known == role
                && known_record.is_some_and(|known| {
                    known.author == record.author
                        && known.created_ms == record.created_ms
                        && known.former_look == record.former_look
                })
        });
        let annotation = match same.and_then(|(_, index)| self.records.get(*index)) {
            Some(known) => known.id,
            None => {
                self.going_on.retain(|(known, _)| *known != role);
                self.going_on.push((role, self.records.len()));
                let id = record.id;
                self.records.push(record);
                id
            }
        };
        AnnotationMark { annotation, role }
    }

    pub fn pause(&mut self) {
        self.going_on.clear();
    }

    pub fn finish(self) -> Vec<Annotation> {
        self.records
    }
}

#[derive(Default)]
pub struct Ends(HashMap<Id, Vec<AnnotationMark>>);

impl Ends {
    pub fn add(&mut self, node: Id, marks: Vec<AnnotationMark>) {
        if !marks.is_empty() {
            self.0.insert(node, marks);
        }
    }

    pub fn settle(&self, nodes: &mut [Node]) {
        if self.0.is_empty() {
            return;
        }
        let mut siblings: HashMap<Option<Id>, Vec<usize>> = HashMap::new();
        for (index, node) in nodes.iter().enumerate() {
            siblings.entry(node.parent).or_default().push(index);
        }
        let mut found: Vec<(usize, AnnotationMark)> = Vec::new();
        for siblings in siblings.values() {
            let mut incoming: Vec<AnnotationMark> = Vec::new();
            for (place, index) in siblings.iter().enumerate() {
                let arrived = std::mem::take(&mut incoming);
                let Some(node) = nodes.get(*index) else {
                    continue;
                };
                let next = siblings.get(place + 1);
                for mark in self.0.get(&node.id).into_iter().flatten() {
                    let has_own = arrived.iter().any(|known| known.role == mark.role);
                    if is_whole(node, mark.role) && !has_own {
                        found.push((*index, *mark));
                    } else {
                        incoming.push(*mark);
                    }
                }
                if node.kind == NodeKind::Paragraph {
                    found.extend(arrived.into_iter().map(|mark| (*index, mark)));
                }
                let is_last = next.is_none_or(|next| {
                    nodes
                        .get(*next)
                        .is_none_or(|next| next.kind != NodeKind::Paragraph)
                });
                let before = place.checked_sub(1).and_then(|place| siblings.get(place));
                let before = before.and_then(|before| nodes.get(*before));
                if is_last && node.text_length() > 0 && !self.0.contains_key(&node.id) {
                    let marks = before.and_then(|before| self.0.get(&before.id));
                    let marks = marks.into_iter().flatten();
                    found.extend(
                        marks
                            .filter(|mark| is_whole(node, mark.role))
                            .map(|mark| (*index, *mark)),
                    );
                }
            }
        }
        for (index, mark) in found {
            if let Some(node) = nodes.get_mut(index) {
                node.annotations = node.annotations.with(mark);
            }
        }
    }
}

fn is_whole(node: &Node, role: AnnotationRole) -> bool {
    let mut runs = node.text().map_or(&[][..], Text::runs).iter();
    node.kind == NodeKind::Paragraph
        && runs.all(|run| run.marks.annotations.iter().any(|mark| mark.role == role))
}
