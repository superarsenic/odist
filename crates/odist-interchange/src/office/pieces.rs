use super::book::CommentPlace;
use odist_core::{
    Annotation, AnnotationMark, AnnotationRole, AnnotationSet, Document, Id, Marks, Node, NodeKind,
    Text, edit,
};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

pub struct Piece<'a> {
    pub start: u32,
    pub text: &'a str,
    pub marks: &'a Marks,
}

pub fn pieces_of<'a>(node: &'a Node, places: &[CommentPlace]) -> Vec<Piece<'a>> {
    let mut pieces = Vec::new();
    let mut rest = node.text().map_or("", Text::as_str);
    let mut start = 0;
    let cuts: BTreeSet<u32> = places.iter().map(|place| place.offset).collect();
    for run in node.text().map_or(&[][..], Text::runs) {
        let end = start + run.length;
        while start < end {
            let cut = cuts.range(start + 1..end).next().copied().unwrap_or(end);
            let length = (cut - start) as usize;
            let bytes = rest
                .char_indices()
                .nth(length)
                .map_or(rest.len(), |(byte, _)| byte);
            let (text, after) = rest.split_at(bytes);
            pieces.push(Piece {
                start,
                text,
                marks: &run.marks,
            });
            rest = after;
            start = cut;
        }
    }
    pieces
}

pub fn change_of<'a>(
    document: &'a Document,
    marks: &AnnotationSet,
    role: AnnotationRole,
) -> Option<&'a Arc<Annotation>> {
    let mut marks = marks.iter().filter(|mark| mark.role == role);
    marks.find_map(|mark| {
        let record = document.annotation(mark.annotation)?;
        (&*record.kind == edit::CHANGE).then_some(record)
    })
}

pub fn author_of(record: &Annotation) -> &str {
    let name = record.data.get("authorName").and_then(|name| name.as_str());
    name.filter(|name| !name.trim().is_empty())
        .unwrap_or("Unknown")
}

pub fn changed_ends(document: &Document) -> HashMap<Id, AnnotationSet> {
    let mut ends: HashMap<Id, Vec<AnnotationMark>> = HashMap::new();
    if !edit::has_changes(document) {
        return HashMap::new();
    }
    let mut open = vec![document.roots()];
    while let Some(siblings) = open.pop() {
        for (index, id) in siblings.iter().enumerate() {
            let Some(node) = document.node(*id) else {
                continue;
            };
            if node.is_container() {
                open.push(node.children());
                continue;
            }
            let before = index.checked_sub(1).and_then(|index| siblings.get(index));
            let before = before.filter(|before| {
                let before = document.node(**before);
                before.is_some_and(|before| before.kind == NodeKind::Paragraph)
            });
            let is_last = index + 1 == siblings.len();
            for role in [AnnotationRole::Insertion, AnnotationRole::Deletion] {
                let Some(change) = change_of(document, &node.annotations, role) else {
                    continue;
                };
                let mark = AnnotationMark {
                    annotation: change.id,
                    role,
                };
                let runs = node.text().map_or(&[][..], Text::runs);
                let mut runs = runs.iter();
                let is_whole =
                    runs.all(|run| change_of(document, &run.marks.annotations, role).is_some());
                let place = match before {
                    Some(before) if !is_whole || is_last => *before,
                    _ if is_whole => *id,
                    _ => continue,
                };
                ends.entry(place).or_default().push(mark);
            }
        }
    }
    let ends = ends.into_iter();
    ends.map(|(id, marks)| (id, marks.into_iter().collect()))
        .collect()
}
