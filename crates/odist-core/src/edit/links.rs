use super::builder::Builder;
use super::typing::insert_marked_text;
use crate::{
    CharOffset, Document, Id, Marks, Position, Selection, Text, Transaction, UndoGrouping,
};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkedText {
    pub node: Id,
    pub from: CharOffset,
    pub to: CharOffset,
    pub address: Arc<str>,
}

impl LinkedText {
    pub fn selection(&self) -> Selection {
        let position = |offset| Position {
            node: self.node,
            offset,
        };
        Selection {
            anchor: position(self.from),
            caret: position(self.to),
        }
    }
}

fn links_of(node: Id, text: &Text) -> Vec<LinkedText> {
    let mut links: Vec<LinkedText> = Vec::new();
    let mut from = 0;
    for run in text.runs() {
        let to = from + run.length;
        if let Some(address) = &run.marks.link {
            let continued = links
                .last_mut()
                .filter(|link| link.to.0 == from && link.address == *address);
            match continued {
                Some(link) => link.to = CharOffset(to),
                None => links.push(LinkedText {
                    node,
                    from: CharOffset(from),
                    to: CharOffset(to),
                    address: Arc::clone(address),
                }),
            }
        }
        from = to;
    }
    links
}

pub fn all_links(document: &Document) -> Vec<LinkedText> {
    let texts = document.paragraphs();
    let texts = texts.filter_map(|node| Some((node.id, node.text()?)));
    texts
        .flat_map(|(node, text)| links_of(node, text))
        .collect()
}

pub fn link_at(document: &Document, position: Position) -> Option<LinkedText> {
    let links = links_of(position.node, document.node(position.node)?.text()?);
    let touching = |link: &LinkedText| (link.from..=link.to).contains(&position.offset);
    links.into_iter().rfind(touching)
}

pub fn link_in(document: &Document, selection: Selection) -> Option<LinkedText> {
    if selection.is_empty() {
        return link_at(document, selection.caret);
    }
    document
        .selected_spans(selection)
        .into_iter()
        .find_map(|span| {
            let links = links_of(span.node, document.node(span.node)?.text()?);
            let mut links = links.into_iter();
            links.find(|link| link.from < span.to && link.to > span.from)
        })
}

pub fn set_link(document: &Document, selection: Selection, address: Option<&str>) -> Transaction {
    let whole = if selection.is_empty() {
        link_at(document, selection.caret).map(|link| link.selection())
    } else {
        None
    };
    let address: Option<Arc<str>> = address.map(Arc::from);
    let mut builder = Builder::new(document, selection);
    for span in document.selected_spans(whole.unwrap_or(selection)) {
        builder.change_marks(span.node, span.from, span.to, |marks| Marks {
            link: address.clone(),
            ..marks.clone()
        });
    }
    builder.finish_keeping_selection()
}

pub fn insert_linked_text(
    document: &Document,
    selection: Selection,
    text: &str,
    address: &str,
    marks: &Marks,
) -> Transaction {
    let marks = Marks {
        link: Some(address.into()),
        ..marks.clone()
    };
    let mut transaction = insert_marked_text(document, selection, text, &marks);
    transaction.grouping = UndoGrouping::Separate;
    transaction
}
