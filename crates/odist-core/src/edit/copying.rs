use super::builder::may_hold_tree;
use crate::text::merged;
use crate::{
    AnnotationSet, Content, Document, Id, MarkRun, Marks, Node, NodeKind, Operation, Place, Text,
    attribute,
};
use std::sync::Arc;

pub(super) struct Copying<'a> {
    source: &'a Document,
    pub(super) operations: Vec<Operation>,
    pub(super) notes: Vec<CopiedNote>,
    page: Option<&'a Document>,
}

#[derive(Clone, Copy)]
pub(super) struct CopiedNote {
    pub(super) original: Id,
    pub(super) copy: Id,
}

impl<'a> Copying<'a> {
    pub(super) fn from(source: &'a Document) -> Self {
        Self {
            source,
            operations: Vec::new(),
            notes: Vec::new(),
            page: None,
        }
    }

    pub(super) fn keeping_ids(source: &'a Document, page: &'a Document) -> Self {
        Self {
            page: Some(page),
            ..Self::from(source)
        }
    }

    fn id_for(&self, original: Id) -> Id {
        self.page
            .filter(|page| page.node(original).is_none())
            .map_or_else(Id::generate, |_| original)
    }

    pub(super) fn copy(&mut self, original: &Node, id: Id, place: Place) {
        let content = match &original.content {
            Content::Text(text) => Content::Text(self.copied_text(text)),
            Content::Children(_) => Content::Children(Arc::default()),
            Content::Leaf => Content::Leaf,
        };
        let copy = Node {
            id,
            parent: place.parent,
            content,
            annotations: AnnotationSet::default(),
            attributes: if place.parent.is_some() {
                original.attributes.with(attribute::BREAK, None)
            } else {
                original.attributes.clone()
            },
            ..original.clone()
        };
        self.insert(place.after, copy);
        self.copy_all(original.children(), Some(id), None);
    }

    pub(super) fn copy_all(
        &mut self,
        originals: &[Id],
        parent: Option<Id>,
        mut after: Option<Id>,
    ) -> Option<Id> {
        let source = self.source;
        for original in originals.iter().filter_map(|id| source.node(*id)) {
            let id = self.id_for(original.id);
            self.copy(original, id, Place { parent, after });
            after = Some(id);
        }
        after
    }

    pub(super) fn copy_fitting(
        &mut self,
        document: &Document,
        originals: &[Id],
        parent: Option<Id>,
        mut after: Option<Id>,
    ) -> Option<Id> {
        let source = self.source;
        for original in originals.iter().filter_map(|id| source.node(*id)) {
            let is_part_of_a_table = matches!(original.kind, NodeKind::Row | NodeKind::Cell);
            if is_part_of_a_table || !may_hold_tree(document, parent, source, original.id) {
                after = self.copy_fitting(document, original.children(), parent, after);
            } else {
                let id = Id::generate();
                self.copy(original, id, Place { parent, after });
                after = Some(id);
            }
        }
        after
    }

    pub(super) fn insert(&mut self, after: Option<Id>, node: Node) {
        self.operations.push(Operation::InsertNode {
            after,
            node: Arc::new(node),
        });
    }

    pub(super) fn copied_text(&mut self, text: &Text) -> Text {
        let runs: Vec<MarkRun> = text
            .runs()
            .iter()
            .flat_map(|run| self.copied_run(run))
            .collect();
        with_runs(text, runs)
    }

    fn copied_run(&mut self, run: &MarkRun) -> Vec<MarkRun> {
        let marks = Marks {
            annotations: AnnotationSet::default(),
            ..run.marks.clone()
        };
        let mark = marks.object.clone();
        let Some((mark, original)) =
            mark.and_then(|mark| Some((Arc::clone(&mark), mark.footnote()?)))
        else {
            return vec![MarkRun {
                length: run.length,
                marks,
            }];
        };
        (0..run.length)
            .map(|_| {
                let copy = Id::generate();
                self.notes.push(CopiedNote { original, copy });
                MarkRun {
                    length: 1,
                    marks: Marks {
                        object: Some(Arc::new(mark.marking(copy))),
                        ..marks.clone()
                    },
                }
            })
            .collect()
    }
}

pub(super) fn without_annotations(text: &Text) -> Text {
    let runs = text.runs().iter().map(|run| MarkRun {
        length: run.length,
        marks: Marks {
            annotations: AnnotationSet::default(),
            ..run.marks.clone()
        },
    });
    with_runs(text, runs)
}

fn with_runs(text: &Text, runs: impl IntoIterator<Item = MarkRun>) -> Text {
    Text::from_runs(text.as_str(), merged(runs)).unwrap_or_else(|| Text::plain(text.as_str()))
}
