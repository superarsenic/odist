use scribe_core::{Bias, Node, Operation, Position, Transaction};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Lost {
    text: String,
    offset: u32,
}

struct Taken<'o> {
    text: &'o str,
    offset: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    position: Position,
    lost: Option<Lost>,
}

impl Place {
    pub fn at(position: Position) -> Self {
        Self {
            position,
            lost: None,
        }
    }

    pub fn position(&self) -> Position {
        self.position
    }

    pub fn follow(&mut self, transaction: &Transaction) {
        let mut operations = transaction.operations.as_slice();
        while let Some((operation, following)) = operations.split_first() {
            operations = self.follow_first(operation, following);
        }
    }

    fn follow_first<'o>(
        &mut self,
        operation: &Operation,
        following: &'o [Operation],
    ) -> &'o [Operation] {
        if let Some(offset) = self.offset_brought_back_by(operation) {
            self.position = moved(self.position, offset);
            self.lost = None;
            return following;
        }
        if let Some((next, rest)) = following.split_first()
            && let Some(position) = replaced_at(self.position, operation, next)
        {
            self.position = position;
            return rest;
        }
        if let Some(taken) = taken_with(self.position, operation) {
            if let Some(rest) = after_return_of(self.position, following) {
                return rest;
            }
            if let Some((landing, rest)) = landing_of(&taken, following) {
                self.position = landing;
                return rest;
            }
            if matches!(operation, Operation::DeleteText { .. }) {
                self.lost = Some(Lost {
                    text: taken.text.to_owned(),
                    offset: taken.offset,
                });
            }
        }
        let mapped = operation.map_position(self.position, Bias::After);
        self.position = mapped.unwrap_or(self.position);
        following
    }

    fn offset_brought_back_by(&self, operation: &Operation) -> Option<u32> {
        let lost = self.lost.as_ref()?;
        let Operation::InsertText { node, offset, text } = operation else {
            return None;
        };
        let is_back = Position::new(*node, offset.0) == self.position && text.as_str() == lost.text;
        is_back.then_some(lost.offset)
    }
}

fn moved(position: Position, by: u32) -> Position {
    Position::new(position.node, position.offset.0 + by)
}

fn text_of(node: &Node) -> &str {
    node.text().map_or("", |text| text.as_str())
}

fn taken_with(position: Position, operation: &Operation) -> Option<Taken<'_>> {
    match operation {
        Operation::RemoveNode { node, .. } if node.id == position.node => Some(Taken {
            text: text_of(node),
            offset: position.offset.0,
        }),
        Operation::DeleteText { node, offset, text } if *node == position.node => {
            let inside = position.offset.0.checked_sub(offset.0)?;
            (inside < text.len().0).then_some(Taken {
                text: text.as_str(),
                offset: inside,
            })
        }
        _ => None,
    }
}

fn after_return_of(position: Position, operations: &[Operation]) -> Option<&[Operation]> {
    let returns = |operation: &Operation| matches!(operation, Operation::InsertNode { node, .. } if node.id == position.node);
    let index = operations.iter().position(returns)?;
    operations.get(index + 1..)
}

fn landing_of<'o>(
    taken: &Taken<'_>,
    operations: &'o [Operation],
) -> Option<(Position, &'o [Operation])> {
    if taken.text.is_empty() {
        return None;
    }
    let landing = |operation: &Operation| match operation {
        Operation::InsertText { node, offset, text } if text.as_str() == taken.text => {
            Some(Position::new(*node, offset.0 + taken.offset))
        }
        Operation::InsertNode { node, .. } if text_of(node) == taken.text => {
            Some(Position::new(node.id, taken.offset))
        }
        _ => None,
    };
    let (index, position) = operations
        .iter()
        .enumerate()
        .find_map(|(index, operation)| Some((index, landing(operation)?)))?;
    Some((position, operations.get(index + 1..)?))
}

fn replaced_at(position: Position, cut: &Operation, next: &Operation) -> Option<Position> {
    let Operation::DeleteText { node, offset, text } = cut else {
        return None;
    };
    let Operation::InsertText {
        node: written_in,
        offset: written_at,
        text: written,
    } = next
    else {
        return None;
    };
    if (written_in, written_at) != (node, offset) || position.node != *node {
        return None;
    }
    let inside = position.offset.0.checked_sub(offset.0)?;
    let (before, after) = (text.len().0, written.len().0);
    let inside = if inside < before {
        inside.min(after)
    } else {
        inside - before + after
    };
    Some(Position::new(*node, offset.0 + inside))
}

#[cfg(test)]
#[path = "../../scribe-search/tests/support/random_edits.rs"]
mod random_edits;

#[cfg(test)]
mod tests {
    use super::Place;
    use super::random_edits::{choices, mixed_document, position, random_edit};
    use proptest::prelude::*;
    use scribe_core::{
        Document, DocumentParts, History, Id, Node, Operation, Position, Text, Transaction,
    };

    fn chapter(texts: &[&str]) -> History {
        let nodes = texts
            .iter()
            .map(|text| Node::paragraph(Text::plain(text)))
            .collect();
        let parts = DocumentParts::in_order(Id::generate(), nodes);
        let document = Document::from_parts(parts).unwrap();
        History::new(document, Id::generate(), Id::generate())
    }

    #[test]
    fn a_place_goes_along_when_paragraphs_with_the_same_text_move() {
        let mut history = chapter(&["same", "same", "end"]);
        let node = |index: usize| history.document().block_at(index).cloned().unwrap();
        let (first, second) = (node(0), node(1));
        let mut place = Place::at(Position::new(second.id, 2));
        let operations = vec![
            Operation::RemoveNode {
                after: Some(first.id),
                node: second.clone(),
            },
            Operation::RemoveNode {
                after: None,
                node: first.clone(),
            },
            Operation::InsertNode {
                after: None,
                node: first.clone(),
            },
            Operation::InsertNode {
                after: Some(first.id),
                node: second.clone(),
            },
        ];
        let entry = history.commit(Transaction::new(operations)).unwrap();
        place.follow(&entry.unwrap().transaction);
        assert_eq!(place.position(), Position::new(second.id, 2));
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(400))]

        #[test]
        fn a_place_stays_inside_its_paragraph_as_long_as_it_exists(
            choices in choices(),
            starts in prop::collection::vec(any::<[u32; 2]>(), 1..6),
            goes_back in any::<bool>(),
        ) {
            let mut history = History::new(mixed_document(), Id::generate(), Id::generate());
            let mut places: Vec<Place> = starts
                .iter()
                .map(|[block, offset]| Place::at(position(history.document(), *block, *offset)))
                .collect();
            for (step, choice) in choices.iter().enumerate() {
                let entry = if goes_back && step % 2 == 1 {
                    history.undo(0).unwrap()
                } else {
                    let edit = random_edit(history.document(), choice);
                    history.commit(edit).unwrap()
                };
                let Some(entry) = entry else {
                    continue;
                };
                for place in &mut places {
                    place.follow(&entry.transaction);
                    let at = place.position();
                    let exists = history.document().node(at.node).is_some();
                    prop_assert!(!exists || history.document().holds_position(at));
                }
            }
        }
    }
}
