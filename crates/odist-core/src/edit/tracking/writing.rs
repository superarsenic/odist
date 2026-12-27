use super::{AUTHOR_NAME, CHANGE, is_change, reviewer_of};
use crate::edit::builder::Builder;
use crate::edit::removal::Removal;
use crate::{
    Annotation, AnnotationMark, AnnotationRole, AnnotationSet, CharOffset, Content, Document, Id,
    MarkRun, Marks, Node, NodeKind, Operation, Position, Reviewer, Selection, Text,
};
use serde_json::{Map, Value};
use std::sync::Arc;

#[derive(Clone)]
pub(in crate::edit) struct Writer {
    reviewer: Arc<Reviewer>,
    begun: Vec<(AnnotationRole, Id)>,
    former_looks: Vec<(Marks, Id)>,
}

impl Writer {
    pub(super) fn of(document: &Document) -> Option<Self> {
        Some(Self {
            reviewer: reviewer_of(document)?,
            begun: Vec::new(),
            former_looks: Vec::new(),
        })
    }

    fn begun(&self, role: AnnotationRole) -> Option<Id> {
        let begun = self.begun.iter().find(|(known, _)| *known == role);
        begun.map(|(_, id)| *id)
    }

    fn record(&self, former_look: Option<Marks>) -> Annotation {
        let mut data = Map::new();
        if !self.reviewer.name.is_empty() {
            data.insert(AUTHOR_NAME.into(), self.reviewer.name.clone().into());
        }
        Annotation {
            id: Id::generate(),
            kind: CHANGE.into(),
            author: self.reviewer.id,
            created_ms: 0,
            parent: None,
            text: "".into(),
            former_look: former_look.map(Arc::new),
            data: Value::Object(data),
        }
    }
}

fn has_role(marks: &AnnotationSet, role: AnnotationRole) -> bool {
    marks.iter().any(|mark| mark.role == role)
}

fn runs_with_places(runs: Vec<MarkRun>, from: CharOffset) -> Vec<(CharOffset, CharOffset, Marks)> {
    let mut start = from.0;
    let runs = runs.into_iter().map(|run| {
        let place = (CharOffset(start), CharOffset(start + run.length), run.marks);
        start += run.length;
        place
    });
    runs.collect()
}

impl Builder {
    pub(in crate::edit) fn tracking(document: &Document, selection: Selection) -> Self {
        let mut builder = Self::new(document, selection);
        builder.writer = Writer::of(document);
        builder
    }

    pub(in crate::edit) fn begin_other_changes(&mut self) {
        if let Some(writer) = &mut self.writer {
            writer.begun.clear();
        }
    }

    fn own_change(&self, marks: &AnnotationSet, role: AnnotationRole) -> Option<Id> {
        let reviewer = self.writer.as_ref()?.reviewer.id;
        let mut marks = marks.iter().filter(|mark| mark.role == role);
        let own = marks.find(|mark| {
            let record = self.document().annotation(mark.annotation);
            record.is_some_and(|record| is_change(record) && record.author == reviewer)
        });
        own.map(|mark| mark.annotation)
    }

    fn own_change_beside(
        &self,
        start: Position,
        end: Position,
        role: AnnotationRole,
    ) -> Option<Id> {
        let marks_at = |position: Position, offset: Option<u32>| {
            let node = self.document().node(position.node)?;
            let marks = node.text()?.marks_at(CharOffset(offset?))?;
            self.own_change(&marks.annotations, role)
        };
        let before = marks_at(start, start.offset.0.checked_sub(1));
        before
            .or_else(|| marks_at(end, Some(end.offset.0)))
            .or_else(|| {
                let node = self.document().node(start.node)?;
                (start.offset.0 == 0)
                    .then(|| self.own_change(&node.annotations, role))
                    .flatten()
            })
    }

    fn change_for(
        &mut self,
        role: AnnotationRole,
        start: Position,
        end: Position,
    ) -> Option<AnnotationMark> {
        let begun = self.writer.as_ref()?.begun(role);
        let known = begun.or_else(|| self.own_change_beside(start, end, role));
        let annotation = match known {
            Some(id) => id,
            None => self.record_change(None)?,
        };
        if begun.is_none()
            && let Some(writer) = &mut self.writer
        {
            writer.begun.push((role, annotation));
        }
        Some(AnnotationMark { annotation, role })
    }

    fn record_change(&mut self, former_look: Option<Marks>) -> Option<Id> {
        let record = self.writer.as_ref()?.record(former_look);
        let id = record.id;
        self.push(Operation::InsertAnnotation(Arc::new(record)));
        Some(id)
    }

    pub(in crate::edit) fn write_text(&mut self, at: Position, text: Text) {
        let mark = if text.is_empty() {
            None
        } else {
            self.change_for(AnnotationRole::Insertion, at, at)
        };
        self.insert_text(at, mark.map_or(text.clone(), |mark| inserted(&text, mark)));
    }

    pub(in crate::edit) fn erase(&mut self, node: Id, from: CharOffset, to: CharOffset) -> u32 {
        if self.writer.is_none() {
            self.cut(node, from, to);
            return 0;
        }
        let runs = self
            .document()
            .node(node)
            .and_then(|node| Some(node.text()?.runs_between(from, to)));
        let runs = runs_with_places(runs.unwrap_or_default(), from);
        let mut kept = 0;
        for (from, to, marks) in runs.into_iter().rev() {
            let own = self.own_change(&marks.annotations, AnnotationRole::Insertion);
            if own.is_some() {
                self.cut(node, from, to);
                continue;
            }
            kept += to.0 - from.0;
            if has_role(&marks.annotations, AnnotationRole::Deletion) {
                continue;
            }
            let (start, end) = (Position::new(node, from.0), Position::new(node, to.0));
            if let Some(mark) = self.change_for(AnnotationRole::Deletion, start, end) {
                self.change_marks(node, from, to, |marks| Marks {
                    annotations: marks.annotations.with(mark),
                    ..marks.clone()
                });
            }
        }
        kept
    }

    pub(in crate::edit) fn mark_break_as_new(&mut self, node: Id, beside: Position) {
        if let Some(mark) = self.change_for(AnnotationRole::Insertion, beside, beside) {
            self.add_annotations(node, &AnnotationSet::from_iter([mark]));
        }
    }

    fn mark_as_erased(&mut self, node: Id) {
        let Some(known) = self.node(node) else {
            return;
        };
        if has_role(&known.annotations, AnnotationRole::Deletion) {
            return;
        }
        let at = Position::new(node, 0);
        if let Some(mark) = self.change_for(AnnotationRole::Deletion, at, at) {
            self.add_annotations(node, &AnnotationSet::from_iter([mark]));
        }
    }

    fn is_own_block(&self, id: Id) -> bool {
        self.node(id).is_some_and(|node| {
            let own = self.own_change(&node.annotations, AnnotationRole::Insertion);
            own.is_some()
        })
    }

    pub(in crate::edit) fn erases_by_marking(&self, id: Id) -> bool {
        self.writer.is_some() && !self.is_own_block(id)
    }

    pub(in crate::edit) fn erase_block(&mut self, id: Id) {
        if self.erases_by_marking(id) {
            self.mark_as_erased(id);
        } else {
            self.remove_node(id);
        }
    }

    pub(in crate::edit) fn erase_break_before(&mut self, id: Id) -> Option<Position> {
        let node = self.node(id)?;
        let previous = self.paragraph_before(&node);
        let is_own = self.own_change(&node.annotations, AnnotationRole::Insertion);
        if self.writer.is_none() {
            return Some(self.merge(previous?.id, &node));
        }
        if is_own.is_some() {
            if let Some(previous) = previous {
                return Some(self.join(&previous, &node));
            }
            if node.text_length() == 0 {
                self.remove_whole(&[id]);
            }
            return None;
        }
        if previous.is_some() || self.follows_an_erased_block(id) {
            self.mark_as_erased(id);
        }
        let previous = previous?;
        Some(Position::new(previous.id, previous.text_length()))
    }

    pub(super) fn join(&mut self, previous: &Node, node: &Node) -> Position {
        let joined = self.merge(previous.id, node);
        if previous.text_length() == 0 && node.text_length() > 0 {
            self.adopt_look(previous.id, node);
        }
        joined
    }

    fn follows_an_erased_block(&self, id: Id) -> bool {
        let place = self.document().place_of(id);
        let previous = place.and_then(|place| self.node(place.after?));
        previous.is_some_and(|node| has_role(&node.annotations, AnnotationRole::Deletion))
    }

    pub(in crate::edit) fn paragraph_before(&self, node: &Node) -> Option<Arc<Node>> {
        if node.kind != NodeKind::Paragraph {
            return None;
        }
        let place = self.document().place_of(node.id)?;
        let previous = self.node(place.after?)?;
        (previous.kind == NodeKind::Paragraph).then_some(previous)
    }

    pub(in crate::edit) fn erase_blocks(&mut self, blocks: &[Id]) {
        if self.writer.is_none() {
            self.remove_whole(blocks);
            return;
        }
        let containers = Removal::of(self.document(), blocks).containers;
        for id in blocks {
            let Some(node) = self.node(*id) else {
                continue;
            };
            let length = CharOffset(node.text_length());
            self.erase(*id, CharOffset(0), length);
            let is_held = containers
                .iter()
                .any(|container| self.document().is_within(*id, *container));
            if node.text().is_none() {
                self.erase_block(*id);
            } else if !is_held {
                if self.is_own_block(*id) {
                    self.erase_break_before(*id);
                } else {
                    self.mark_as_erased(*id);
                }
            }
        }
        for id in containers {
            if self.is_own_block(id) {
                self.remove_container(id);
            } else {
                self.mark_as_erased(id);
            }
        }
    }

    pub(in crate::edit) fn write_nodes(
        &mut self,
        after: Option<Id>,
        beside: Position,
        nodes: Vec<Node>,
    ) {
        let Some(mark) = self.change_for(AnnotationRole::Insertion, beside, beside) else {
            self.insert_nodes(after, nodes);
            return;
        };
        let nodes = nodes
            .into_iter()
            .map(|node| inserted_node(node, mark, true));
        self.insert_nodes(after, nodes.collect());
    }

    pub(in crate::edit) fn push_written(
        &mut self,
        operations: Vec<Operation>,
        parent: Option<Id>,
        beside: Position,
    ) {
        let Some(mark) = (!operations.is_empty())
            .then(|| self.change_for(AnnotationRole::Insertion, beside, beside))
            .flatten()
        else {
            self.push_all(operations);
            return;
        };
        let operations = operations.into_iter().map(|operation| match operation {
            Operation::InsertNode { after, node } => {
                let is_outermost = node.parent == parent;
                let node = inserted_node(Node::clone(&node), mark, is_outermost);
                Operation::InsertNode {
                    after,
                    node: Arc::new(node),
                }
            }
            other => other,
        });
        self.push_all(operations.collect());
    }

    pub(in crate::edit) fn format(
        &mut self,
        node: Id,
        from: CharOffset,
        to: CharOffset,
        change: impl Fn(&Marks) -> Marks,
    ) {
        if self.writer.is_none() {
            self.change_marks(node, from, to, change);
            return;
        }
        let runs = self
            .document()
            .node(node)
            .and_then(|node| Some(node.text()?.runs_between(from, to)));
        for (from, to, marks) in runs_with_places(runs.unwrap_or_default(), from) {
            let mut changed = change(&marks);
            if changed != marks {
                changed.annotations = self.reformatted(&marks, &changed.look_only());
            }
            self.change_marks(node, from, to, |_| changed.clone());
        }
    }

    fn reformatted(&mut self, marks: &Marks, look: &Marks) -> AnnotationSet {
        let known = &marks.annotations;
        if self.own_change(known, AnnotationRole::Insertion).is_some() {
            return known.clone();
        }
        let formatted = known
            .iter()
            .find(|mark| mark.role == AnnotationRole::Formatting);
        if let Some(mark) = formatted {
            let record = self.document().annotation(mark.annotation);
            let former = record.and_then(|record| record.former_look.as_deref());
            return if former == Some(look) {
                known.without(mark.annotation)
            } else {
                known.clone()
            };
        }
        let former = marks.look_only();
        let begun = self.writer.as_ref().and_then(|writer| {
            let mut looks = writer.former_looks.iter();
            looks.find(|(look, _)| *look == former).map(|(_, id)| *id)
        });
        let annotation = begun.or_else(|| {
            let id = self.record_change(Some(former.clone()))?;
            if let Some(writer) = &mut self.writer {
                writer.former_looks.push((former, id));
            }
            Some(id)
        });
        annotation.map_or_else(
            || known.clone(),
            |annotation| {
                known.with(AnnotationMark {
                    annotation,
                    role: AnnotationRole::Formatting,
                })
            },
        )
    }
}

fn inserted(text: &Text, mark: AnnotationMark) -> Text {
    let runs = text.runs().iter().map(|run| MarkRun {
        length: run.length,
        marks: Marks {
            annotations: run.marks.annotations.ranges().with(mark),
            ..run.marks.clone()
        },
    });
    Text::from_runs(text.as_str(), runs.collect()).unwrap_or_else(|| text.clone())
}

fn inserted_node(node: Node, mark: AnnotationMark, is_outermost: bool) -> Node {
    let content = match &node.content {
        Content::Text(text) => Content::Text(inserted(text, mark)),
        other => other.clone(),
    };
    Node {
        content,
        annotations: if is_outermost {
            node.annotations.with(mark)
        } else {
            node.annotations.clone()
        },
        ..node
    }
}
