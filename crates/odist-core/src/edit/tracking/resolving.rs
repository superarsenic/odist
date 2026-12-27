use super::{has_changes, is_change};
use crate::edit::builder::Builder;
use crate::edit::settled;
use crate::{
    AnnotationMark, AnnotationRole, AnnotationSet, Bias, CharOffset, Document, Id, Marks, Node,
    NodeKind, Position, Selection, Transaction, UndoGrouping,
};
use std::collections::HashSet;
use std::sync::Arc;

pub fn changes_in(document: &Document, selection: Selection) -> HashSet<Id> {
    let (start, end) = document.ordered(selection);
    let mut found = HashSet::new();
    let mut add = |marks: &AnnotationSet| {
        let marks = marks.iter().filter(|mark| {
            let record = document.annotation(mark.annotation);
            record.is_some_and(|record| is_change(record))
        });
        found.extend(marks.map(|mark| mark.annotation));
    };
    for span in document.selected_spans(selection) {
        let Some(node) = document.node(span.node) else {
            continue;
        };
        let covers_the_break = node.id != start.node;
        if covers_the_break || node.text().is_none() || node.text_length() == 0 {
            add(&node.annotations);
        }
        for holder in document.ancestors(node.id) {
            add(&holder.annotations);
        }
        let Some(text) = node.text() else {
            continue;
        };
        if start == end {
            let offset = span.from.0;
            let before = offset.checked_sub(1);
            for offset in [Some(offset), before].into_iter().flatten() {
                if let Some(marks) = text.marks_at(CharOffset(offset)) {
                    add(&marks.annotations);
                }
            }
            if offset == 0 {
                add(&node.annotations);
            }
        }
        for run in text.runs_between(span.from, span.to) {
            add(&run.marks.annotations);
        }
    }
    found
}

pub fn resolve_changes(
    document: &Document,
    selection: Selection,
    chosen: &HashSet<Id>,
    is_accepted: bool,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let chosen: HashSet<Id> = chosen
        .iter()
        .copied()
        .filter(|id| {
            document
                .annotation(*id)
                .is_some_and(|record| is_change(record))
        })
        .collect();
    if chosen.is_empty() {
        return builder.finish_keeping_selection();
    }
    let resolving = Resolving {
        chosen: &chosen,
        is_accepted,
    };
    resolving.run(&mut builder);
    let index = document.block_index(selection.caret.node).unwrap_or(0);
    let caret = builder
        .operations()
        .iter()
        .try_fold(selection.caret, |caret, operation| {
            operation.map_position(caret, Bias::Before)
        })
        .filter(|caret| builder.document().holds_position(*caret))
        .or_else(|| {
            let changed = builder.document();
            let last = changed.block_count().checked_sub(1)?;
            let node = changed.block_at(index.min(last))?;
            Some(Position::new(node.id, 0))
        });
    match caret {
        Some(caret) => builder.finish(UndoGrouping::Separate, caret),
        None => builder.finish_keeping_selection(),
    }
}

pub fn accepted(document: &Document) -> Document {
    if !has_changes(document) {
        return document.clone();
    }
    let every = document.annotations().filter(|record| is_change(record));
    let every: HashSet<Id> = every.map(|record| record.id).collect();
    let first = document.first_block().map_or(Id::NIL, |node| node.id);
    let at = Selection::at(Position::new(first, 0));
    let resolved = resolve_changes(document, at, &every, true);
    let resolved = settled(document, resolved);
    document
        .apply(&resolved)
        .unwrap_or_else(|_| document.clone())
}

struct Resolving<'a> {
    chosen: &'a HashSet<Id>,
    is_accepted: bool,
}

impl Resolving<'_> {
    fn is_chosen(&self, mark: &AnnotationMark) -> bool {
        self.chosen.contains(&mark.annotation)
    }

    fn removes(&self, marks: &AnnotationSet) -> bool {
        let removed = if self.is_accepted {
            AnnotationRole::Deletion
        } else {
            AnnotationRole::Insertion
        };
        marks
            .iter()
            .any(|mark| mark.role == removed && self.is_chosen(mark))
    }

    fn rest(&self, marks: &AnnotationSet) -> AnnotationSet {
        let marks = marks.iter().copied();
        marks.filter(|mark| !self.is_chosen(mark)).collect()
    }

    fn run(&self, builder: &mut Builder) {
        for node in nodes_in_order(builder.document()) {
            if builder.node(node.id).is_none() {
                continue;
            }
            if node.is_container() {
                if self.removes(&node.annotations) {
                    builder.remove_container(node.id);
                } else {
                    builder.set_annotations(node.id, self.rest(&node.annotations));
                }
            } else {
                self.settle_text(builder, &node);
            }
        }
        for node in nodes_in_order(builder.document()) {
            if node.is_container() || !self.removes(&node.annotations) {
                continue;
            }
            if node.kind == NodeKind::Paragraph {
                self.join_to_previous(builder, node.id);
            } else {
                builder.remove_whole(&[node.id]);
            }
        }
        builder.ensure_trailing_paragraph();
    }

    fn settle_text(&self, builder: &mut Builder, node: &Node) {
        if !self.removes(&node.annotations) {
            builder.set_annotations(node.id, self.rest(&node.annotations));
        }
        let mut end = node.text_length();
        let runs = node.text().map(|text| text.runs().to_vec());
        for run in runs.unwrap_or_default().iter().rev() {
            let start = end - run.length;
            let (from, to) = (CharOffset(start), CharOffset(end));
            end = start;
            if self.removes(&run.marks.annotations) {
                builder.cut(node.id, from, to);
                continue;
            }
            let rest = self.rest(&run.marks.annotations);
            if rest == run.marks.annotations {
                continue;
            }
            let former = self.former_look(builder.document(), &run.marks.annotations);
            let marks = Marks {
                annotations: rest,
                ..former.map_or_else(
                    || run.marks.clone(),
                    |former| former.with_content_of(&run.marks),
                )
            };
            builder.change_marks(node.id, from, to, |_| marks.clone());
        }
    }

    fn former_look(&self, document: &Document, marks: &AnnotationSet) -> Option<Marks> {
        if self.is_accepted {
            return None;
        }
        let mut formatted = marks
            .iter()
            .filter(|mark| mark.role == AnnotationRole::Formatting && self.is_chosen(mark));
        let record = document.annotation(formatted.next()?.annotation)?;
        record.former_look.as_deref().cloned()
    }

    fn join_to_previous(&self, builder: &mut Builder, id: Id) {
        let Some(node) = builder.node(id) else {
            return;
        };
        let Some(previous) = builder.paragraph_before(&node) else {
            if node.text_length() == 0 && has_a_sibling(builder.document(), &node) {
                builder.remove_whole(&[id]);
            } else {
                builder.set_annotations(id, self.rest(&node.annotations));
            }
            return;
        };
        builder.join(&previous, &node);
    }
}

fn has_a_sibling(document: &Document, node: &Node) -> bool {
    let siblings = document.siblings(node.parent).iter();
    siblings
        .filter(|id| **id != node.id)
        .filter_map(|id| document.node(*id))
        .any(|sibling| sibling.kind != NodeKind::Notes)
}

fn nodes_in_order(document: &Document) -> Vec<Arc<Node>> {
    let mut found = Vec::new();
    let mut open: Vec<Id> = document.roots().iter().rev().copied().collect();
    while let Some(node) = open.pop().and_then(|id| document.node(id)) {
        found.push(Arc::clone(node));
        open.extend(node.children().iter().rev().copied());
    }
    found
}
