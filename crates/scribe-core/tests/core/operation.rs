use crate::sample::{at, block, container, custom, document_of, everything, paragraph, texts};
use proptest::prelude::*;
use scribe_core::{
    Annotation, AnnotationMark, AnnotationRole, AnnotationSet, ApplyError, Bias, CharOffset,
    Content, Document, Id, InlineObject, Look, MAX_CONTAINER_DEPTH, MarkRun, Marks, Node, NodeKind,
    Operation, Place, Position, StyleRef, Text, Transaction,
};
use serde_json::{Value, json};
use std::sync::Arc;

fn insert(node: Id, offset: u32, text: &str) -> Operation {
    Operation::InsertText {
        node,
        offset: CharOffset(offset),
        text: Text::plain(text),
    }
}

fn delete(node: Id, offset: u32, text: &str) -> Operation {
    Operation::DeleteText {
        node,
        offset: CharOffset(offset),
        text: Text::plain(text),
    }
}

fn insert_node(after: Option<Id>, node: Node) -> Operation {
    Operation::InsertNode {
        after,
        node: Arc::new(node),
    }
}

fn remove_node(document: &Document, id: Id) -> Operation {
    Operation::RemoveNode {
        after: document.place_of(id).unwrap().after,
        node: Arc::clone(document.node(id).unwrap()),
    }
}

fn move_node(document: &Document, node: Id, to: Place) -> Operation {
    let from = document.place_of(node).unwrap();
    Operation::MoveNode {
        node,
        from_parent: from.parent,
        from_after: from.after,
        to_parent: to.parent,
        to_after: to.after,
    }
}

fn set_style(node: Id, from: StyleRef, to: StyleRef) -> Operation {
    Operation::SetStyle { node, from, to }
}

fn set_attribute(node: Id, name: &str, from: Option<Value>, to: Option<Value>) -> Operation {
    Operation::SetAttribute {
        node,
        name: name.into(),
        from,
        to,
    }
}

fn set_detail(name: &str, from: Option<Value>, to: Option<Value>) -> Operation {
    Operation::SetDetail {
        name: name.into(),
        from,
        to,
    }
}

fn format(node: Id, offset: u32, length: u32, from: Marks, to: Marks) -> Operation {
    let runs = |marks| Arc::from([MarkRun { length, marks }]);
    Operation::FormatText {
        node,
        offset: CharOffset(offset),
        from: runs(from),
        to: runs(to),
    }
}

fn comment() -> Annotation {
    Annotation {
        id: Id::generate(),
        kind: "comment".into(),
        author: Id::generate(),
        created_ms: 1,
        parent: None,
        text: "why?".into(),
        former_look: None,
        data: Value::Null,
    }
}

fn error(document: &Document, operation: Operation) -> ApplyError {
    document.apply_operation(&operation).unwrap_err()
}

#[test]
fn text_is_inserted_at_the_code_point_offset() {
    let document = document_of(&["hllo"]);
    let id = block(&document, 0).id;
    let changed = document.apply_operation(&insert(id, 1, "e")).unwrap();
    assert_eq!(texts(&changed), ["hello"]);
    assert_eq!(texts(&document), ["hllo"]);
}

#[test]
fn offsets_count_code_points() {
    let document = document_of(&["a😀b"]);
    let id = block(&document, 0).id;
    let changed = document.apply_operation(&delete(id, 1, "😀")).unwrap();
    assert_eq!(texts(&changed), ["ab"]);
}

#[test]
fn wrong_operations_are_refused() {
    let document = document_of(&["abc"]);
    let node = block(&document, 0).clone();
    let id = node.id;
    let bold = Marks::of(Look::BOLD);
    for (operation, expected) in [
        (insert(id, 4, "x"), ApplyError::OffsetOutOfRange),
        (insert(Id::generate(), 0, "x"), ApplyError::NodeNotFound),
        (insert(id, 0, ""), ApplyError::EmptyOperation),
        (delete(id, 0, "x"), ApplyError::ContentMismatch),
        (delete(id, 2, "cd"), ApplyError::OffsetOutOfRange),
        (delete(id, u32::MAX, "cd"), ApplyError::OffsetOutOfRange),
        (delete(id, 0, ""), ApplyError::EmptyOperation),
        (insert_node(None, node), ApplyError::NodeAlreadyExists),
        (
            set_style(id, StyleRef::Heading(1), StyleRef::Body),
            ApplyError::ContentMismatch,
        ),
        (
            set_style(id, StyleRef::Body, StyleRef::Body),
            ApplyError::EmptyOperation,
        ),
        (
            set_style(id, StyleRef::Body, StyleRef::Heading(9)),
            ApplyError::InvalidStructure,
        ),
        (
            set_attribute(id, "columns", Some(json!(1)), None),
            ApplyError::ContentMismatch,
        ),
        (
            set_attribute(id, "", None, Some(json!(1))),
            ApplyError::InvalidStructure,
        ),
        (
            format(id, 0, 2, bold.clone(), Marks::default()),
            ApplyError::ContentMismatch,
        ),
        (
            format(id, 2, 2, Marks::default(), bold),
            ApplyError::OffsetOutOfRange,
        ),
        (
            format(id, 0, 2, Marks::default(), Marks::default()),
            ApplyError::EmptyOperation,
        ),
        (
            set_detail("title", None, Some(json!(""))),
            ApplyError::InvalidStructure,
        ),
    ] {
        assert_eq!(
            error(&document, operation.clone()),
            expected,
            "{operation:?}"
        );
    }
    assert_eq!(texts(&document), ["abc"]);
}

#[test]
fn an_object_is_only_put_on_its_character() {
    let document = document_of(&["a\u{FFFC}"]);
    let id = block(&document, 0).id;
    let pin = Marks {
        object: Some(Arc::new(InlineObject {
            kind: "acme.maps/pin".into(),
            data: json!({"at": 3}),
        })),
        ..Marks::default()
    };
    let on_letter = format(id, 0, 1, Marks::default(), pin.clone());
    assert_eq!(error(&document, on_letter), ApplyError::InvalidStructure);
    let typed = Operation::InsertText {
        node: id,
        offset: CharOffset(0),
        text: Text::marked("x", pin.clone()),
    };
    assert_eq!(error(&document, typed), ApplyError::InvalidStructure);
    let on_character = format(id, 1, 1, Marks::default(), pin);
    assert!(document.apply_operation(&on_character).is_ok());
}

#[test]
fn every_operation_is_undone_by_its_inverse() {
    let document = everything();
    let first = block(&document, 0).id;
    let boxed = block(&document, 1).id;
    let picture = block(&document, 3).id;
    let end = block(&document, 8).id;
    let callout = document.node(boxed).unwrap().parent.unwrap();
    let annotation = Arc::new(comment());
    let annotated = AnnotationSet::from_iter([AnnotationMark {
        annotation: annotation.id,
        role: AnnotationRole::Range,
    }]);
    let into_callout = Place {
        parent: Some(callout),
        after: Some(boxed),
    };
    let to_front = Place {
        parent: None,
        after: None,
    };
    for operation in [
        insert(first, 5, " line"),
        delete(first, 0, "tit"),
        format(first, 1, 2, Marks::default(), Marks::of(Look::ITALIC)),
        insert_node(Some(first), paragraph("extra")),
        insert_node(None, paragraph("extra")),
        insert_node(Some(boxed), paragraph("extra").inside(callout)),
        remove_node(&document, first),
        remove_node(&document, boxed),
        move_node(&document, picture, into_callout),
        move_node(&document, callout, to_front),
        move_node(&document, end, to_front),
        set_style(first, StyleRef::Heading(1), StyleRef::Body),
        set_attribute(picture, "width", None, Some(json!(40))),
        set_detail("author", None, Some(json!("Ada"))),
        Operation::SetNodeAnnotations {
            node: callout,
            from: AnnotationSet::default(),
            to: annotated,
        },
        Operation::InsertAnnotation(annotation),
    ] {
        let changed = document.apply_operation(&operation).unwrap();
        assert_ne!(changed, document);
        let restored = changed.apply_operation(&operation.invert()).unwrap();
        assert_eq!(restored, document, "{operation:?}");
        assert_eq!(operation.invert().invert(), operation);
    }
}

#[test]
fn an_annotation_is_changed_and_removed_only_as_it_is() {
    let document = document_of(&[""]);
    let first = Arc::new(comment());
    let second = Arc::new(Annotation {
        text: "because".into(),
        ..Annotation::clone(&first)
    });
    let added = Operation::InsertAnnotation(Arc::clone(&first));
    let document = document.apply_operation(&added).unwrap();
    assert_eq!(error(&document, added), ApplyError::NodeAlreadyExists);
    let change = Operation::ChangeAnnotation {
        from: Arc::clone(&first),
        to: Arc::clone(&second),
    };
    let changed = document.apply_operation(&change).unwrap();
    assert_eq!(changed.annotation(first.id), Some(&second));
    let stale = Operation::RemoveAnnotation(first);
    assert_eq!(error(&changed, stale), ApplyError::ContentMismatch);
    assert_eq!(changed.apply_operation(&change.invert()), Ok(document));
}

#[test]
fn a_node_is_removed_only_with_its_exact_content_and_place() {
    let document = document_of(&["first", "second"]);
    let first = block(&document, 0).id;
    let second = block(&document, 1).clone();
    let stale = Node {
        content: Content::Text(Text::plain("changed")),
        ..second.clone()
    };
    for (after, node) in [(Some(first), stale), (None, second)] {
        let node = Arc::new(node);
        let operation = Operation::RemoveNode { after, node };
        assert_eq!(error(&document, operation), ApplyError::ContentMismatch);
    }
}

#[test]
fn nodes_are_not_put_where_they_do_not_belong() {
    let document = everything();
    let first = block(&document, 0).id;
    let boxed = block(&document, 1);
    let callout = boxed.parent.unwrap();
    let notes = *document.roots().last().unwrap();
    for wrong in [
        insert_node(Some(notes), paragraph("after the notes")),
        insert_node(Some(first), container(NodeKind::Notes)),
        insert_node(Some(first), container(NodeKind::Row)),
        insert_node(Some(first), paragraph("").inside(callout)),
        insert_node(None, custom("")),
        insert_node(None, Node::container(NodeKind::Unknown("table".into()))),
        insert_node(None, Node::container(NodeKind::Paragraph)),
        insert_node(None, paragraph("").inside(first)),
        remove_node(&document, callout),
        move_node(
            &document,
            callout,
            Place {
                parent: Some(callout),
                after: Some(boxed.id),
            },
        ),
        move_node(
            &document,
            notes,
            Place {
                parent: None,
                after: Some(first),
            },
        ),
        move_node(
            &document,
            first,
            Place {
                parent: None,
                after: Some(notes),
            },
        ),
    ] {
        assert_eq!(error(&document, wrong), ApplyError::InvalidStructure);
    }
}

#[test]
fn nothing_is_nested_too_deeply_by_inserting_or_moving() {
    let mut document = document_of(&["text"]);
    let first = block(&document, 0).id;
    let mut parent = None;
    for _ in 0..MAX_CONTAINER_DEPTH {
        let next = custom("acme.ttrpg/box").inside(parent);
        parent = Some(next.id);
        document = document.apply_operation(&insert_node(None, next)).unwrap();
    }
    let deeper = insert_node(None, custom("acme.ttrpg/box").inside(parent));
    assert_eq!(error(&document, deeper), ApplyError::InvalidStructure);
    let other = custom("acme.ttrpg/box");
    let id = other.id;
    let document = document
        .apply_operation(&insert_node(Some(first), other))
        .unwrap();
    let inside = Place {
        parent,
        after: None,
    };
    let moved = move_node(&document, id, inside);
    assert_eq!(error(&document, moved), ApplyError::InvalidStructure);
    assert!(
        document
            .apply_operation(&move_node(&document, first, inside))
            .is_ok()
    );
}

#[test]
fn a_transaction_may_not_leave_a_hole() {
    let document = everything();
    let title = block(&document, 0).id;
    let left = block(&document, 4).id;
    let emptied = Transaction::new(vec![remove_node(&document, left)]);
    assert_eq!(document.apply(&emptied), Err(ApplyError::InvalidStructure));
    let cell = document.node(left).unwrap().parent;
    let refilled = Transaction::new(vec![
        remove_node(&document, left),
        insert_node(None, paragraph("new").inside(cell)),
    ]);
    assert_eq!(texts(&document.apply(&refilled).unwrap())[4], "new");
    let to_title = Place {
        parent: None,
        after: Some(title),
    };
    let moved_out = Transaction::new(vec![move_node(&document, left, to_title)]);
    assert_eq!(
        document.apply(&moved_out),
        Err(ApplyError::InvalidStructure)
    );
    let empty_box = Transaction::new(vec![insert_node(None, container(NodeKind::Callout))]);
    assert_eq!(
        document.apply(&empty_box),
        Err(ApplyError::InvalidStructure)
    );
    let single = document_of(&["only"]);
    let id = block(&single, 0).id;
    let nothing_left = Transaction::new(vec![remove_node(&single, id)]);
    assert_eq!(
        single.apply(&nothing_left),
        Err(ApplyError::InvalidStructure)
    );
}

#[test]
fn positions_follow_text_edits() {
    let node = Id::generate();
    let other = Id::generate();
    let map = |operation: &Operation, node, offset, bias| {
        operation
            .map_position(Position::new(node, offset), bias)
            .map(|position| position.offset.0)
    };
    let inserted = insert(node, 3, "xy");
    assert_eq!(map(&inserted, node, 2, Bias::After), Some(2));
    assert_eq!(map(&inserted, node, 3, Bias::After), Some(5));
    assert_eq!(map(&inserted, node, 3, Bias::Before), Some(3));
    assert_eq!(map(&inserted, node, 4, Bias::After), Some(6));
    assert_eq!(map(&inserted, other, 4, Bias::After), Some(4));
    let deleted = delete(node, 2, "abc");
    for (before, after) in [(2, 2), (4, 2), (5, 2), (7, 4)] {
        assert_eq!(map(&deleted, node, before, Bias::After), Some(after));
    }
    let document = document_of(&["x"]);
    let removed = remove_node(&document, block(&document, 0).id);
    assert_eq!(removed.map_position(at(&document, 0, 1), Bias::After), None);
    let both = Transaction::new(vec![inserted, deleted]);
    let mapped = both.map_position(Position::new(node, 6), Bias::After);
    assert_eq!(mapped, Some(Position::new(node, 5)));
}

#[test]
fn unchanged_nodes_and_the_order_are_shared() {
    let document = document_of(&["a", "b", "c"]);
    let id = block(&document, 1).id;
    let edited = document.apply_operation(&insert(id, 0, "x")).unwrap();
    for index in [0, 2] {
        let (one, other) = (document.block_at(index), edited.block_at(index));
        assert!(Arc::ptr_eq(one.unwrap(), other.unwrap()));
    }
    assert_eq!(block(&edited, 1).text().unwrap().as_str(), "xb");
    let longer = edited
        .apply_operation(&insert_node(None, paragraph("new")))
        .unwrap();
    assert_eq!(longer.block_index(id), Some(2));
    assert_eq!(edited.block_index(id), Some(1));
}

#[test]
fn a_transaction_gives_the_same_as_its_operations_one_by_one() {
    let document = document_of(&["alpha", "beta"]);
    let first = block(&document, 0).id;
    let second = block(&document, 1).id;
    let mut transaction = Transaction::new(vec![
        insert(first, 5, "!"),
        delete(first, 0, "al"),
        set_style(first, StyleRef::Body, StyleRef::Title),
        insert(second, 0, "_"),
        insert(first, 0, "AL"),
        insert_node(Some(second), paragraph("gamma")),
        set_attribute(second, "alignment", None, Some(json!("end"))),
        format(second, 0, 2, Marks::default(), Marks::of(Look::BOLD)),
    ]);
    let stepwise = transaction
        .operations
        .iter()
        .try_fold(document.clone(), |document, operation| {
            document.apply_operation(operation)
        });
    let together = document.apply(&transaction).unwrap();
    assert_eq!(stepwise, Ok(together.clone()));
    assert_eq!(texts(&together), ["ALpha!", "_beta", "gamma"]);
    transaction.operations.insert(2, delete(first, 0, "bad"));
    assert_eq!(
        document.apply(&transaction),
        Err(ApplyError::ContentMismatch)
    );
}

fn arbitrary_operation(document: &Document, choice: [u32; 5]) -> Operation {
    let [kind, a, b, c, d] = choice;
    let ids = every_id(document);
    let pick = |number: u32| ids[number as usize % ids.len()];
    let maybe = |number: u32| (!number.is_multiple_of(4)).then(|| pick(number));
    let node = pick(a);
    let held = document.node(node).unwrap();
    let length = held.text_length();
    let (from, to) = {
        let (one, other) = (b % (length + 2), c % (length + 2));
        (CharOffset(one.min(other)), CharOffset(one.max(other)))
    };
    let covered = held.text().and_then(|text| text.slice(from, to));
    match (kind % 8, covered) {
        (0, Some(text)) => Operation::DeleteText {
            node,
            offset: from,
            text,
        },
        (1, Some(text)) => Operation::FormatText {
            node,
            offset: from,
            from: text.runs().into(),
            to: Arc::from([MarkRun {
                length: text.len().0,
                marks: Marks::of(Look::BOLD),
            }]),
        },
        (2, _) => {
            let new = match d % 3 {
                0 => paragraph("né"),
                1 => custom("acme.ttrpg/box"),
                _ => container(NodeKind::Table),
            };
            insert_node(maybe(b), new.inside(maybe(c)))
        }
        (3, _) => remove_node(document, node),
        (4 | 5, _) => {
            let to = Place {
                parent: maybe(b),
                after: maybe(c),
            };
            move_node(document, node, to)
        }
        (6, _) => set_attribute(
            node,
            "columns",
            held.attributes.get("columns").cloned(),
            (b % 3 > 0).then(|| json!(b % 3)),
        ),
        _ => insert(node, b % (length + 2), "🎲x"),
    }
}

fn every_id(document: &Document) -> Vec<Id> {
    let mut ids = document.roots().to_vec();
    let mut next = 0;
    while let Some(id) = ids.get(next).copied() {
        ids.extend(document.node(id).unwrap().children());
        next += 1;
    }
    ids
}

proptest! {
    #[test]
    fn whatever_applies_can_be_undone_and_keeps_positions_valid(
        choices in proptest::collection::vec(any::<[u32; 5]>(), 1..60),
        place in any::<[u32; 2]>(),
        prefers_before in any::<bool>(),
    ) {
        let original = everything();
        let mut document = original.clone();
        let mut applied = Vec::new();
        let start = block(&original, place[0] as usize % original.block_count());
        let bias = if prefers_before { Bias::Before } else { Bias::After };
        let mut position = Some(Position::new(start.id, place[1] % (start.text_length() + 1)));
        for choice in choices {
            let operation = arbitrary_operation(&document, choice);
            let Ok(changed) = document.apply_operation(&operation) else {
                continue;
            };
            prop_assert_eq!(changed.apply_operation(&operation.invert()), Ok(document));
            position = position.and_then(|position| operation.map_position(position, bias));
            if let Some(position) = position {
                prop_assert!(changed.holds_position(position));
            }
            if changed.roots().is_empty() {
                document = changed.apply_operation(&operation.invert()).unwrap();
                position = None;
                continue;
            }
            document = changed;
            applied.push(operation);
        }
        let back = Transaction::new(applied.iter().rev().map(Operation::invert).collect());
        prop_assert_eq!(document.apply(&back), Ok(original));
    }

    #[test]
    fn a_transaction_is_refused_exactly_when_it_would_damage_the_document(
        choices in proptest::collection::vec(any::<[u32; 5]>(), 1..8),
    ) {
        let document = everything();
        let mut stepwise = document.clone();
        let mut operations = Vec::new();
        for choice in choices {
            if stepwise.roots().is_empty() {
                break;
            }
            let operation = arbitrary_operation(&stepwise, choice);
            if let Ok(changed) = stepwise.apply_operation(&operation) {
                stepwise = changed;
                operations.push(operation);
            }
        }
        let applied = document.apply(&Transaction::new(operations));
        match stepwise.validate() {
            Ok(()) => prop_assert_eq!(applied, Ok(stepwise)),
            Err(_) => prop_assert_eq!(applied, Err(ApplyError::InvalidStructure)),
        }
    }
}

#[test]
fn neighbours_are_inserted_and_removed_together_in_any_order() {
    let document = document_of(&["a", "z"]);
    let first = block(&document, 0).id;
    let new: Vec<Node> = ["b", "c", "d", "e"].map(paragraph).to_vec();
    let mut operations = vec![insert_node(Some(first), new[3].clone())];
    for node in new[..3].iter().rev() {
        operations.push(insert_node(Some(first), node.clone()));
    }
    let longer = document.apply(&Transaction::new(operations)).unwrap();
    assert_eq!(texts(&longer), ["a", "b", "c", "d", "e", "z"]);
    let removals = [(1, 0), (2, 0), (4, 3), (3, 0)]
        .map(|(index, after)| Operation::RemoveNode {
            after: Some(block(&longer, after).id),
            node: Arc::clone(longer.block_at(index).unwrap()),
        })
        .to_vec();
    let mut wrong = removals.clone();
    assert_eq!(longer.apply(&Transaction::new(removals)), Ok(document));
    wrong.swap(0, 1);
    let refused = longer.apply(&Transaction::new(wrong));
    assert_eq!(refused, Err(ApplyError::ContentMismatch));
}

#[test]
fn a_table_is_built_and_taken_apart_in_one_transaction() {
    let document = document_of(&["before"]);
    let table = container(NodeKind::Table);
    let row = container(NodeKind::Row).inside(table.id);
    let cell = container(NodeKind::Cell).inside(row.id);
    let text = paragraph("x").inside(cell.id);
    let first = block(&document, 0).id;
    let transaction = Transaction::new(vec![
        insert_node(Some(first), table),
        insert_node(None, row),
        insert_node(None, cell),
        insert_node(None, text),
    ]);
    let changed = document.apply(&transaction).unwrap();
    assert_eq!(texts(&changed), ["before", "x"]);
    let back = Transaction::new(transaction.inverted_operations().collect());
    assert_eq!(changed.apply(&back), Ok(document));
}
