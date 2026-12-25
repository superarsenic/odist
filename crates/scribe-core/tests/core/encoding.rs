use crate::sample::{comment, paragraph};
use scribe_core::encoding::{
    annotation_from, annotation_value, annotations_from, marks_from, marks_value, node_from,
    node_value, operations_from, operations_value, text_from,
};
use scribe_core::{
    Annotation, AnnotationMark, AnnotationRole, AnnotationSet, Attributes, CharOffset,
    CharacterStyleRef, ColorChoice, Content, Id, InlineObject, Look, Marks, NamedColor, Node,
    NodeKind, Operation, Rgb, StyleRef, Text, Transaction,
};
use serde_json::{Value, json};
use std::sync::Arc;

fn through_text(value: &Value) -> Value {
    serde_json::from_str(&value.to_string()).unwrap()
}

pub fn assert_encoded(transaction: &Transaction) {
    let written = operations_value(&transaction.operations);
    let read = operations_from(through_text(&written)).unwrap();
    assert_eq!(read, transaction.operations);
}

fn every_mark() -> Marks {
    let annotation = |role| AnnotationMark {
        annotation: Id::generate(),
        role,
    };
    Marks {
        look: Look::BOLD | Look::SMALL_CAPS | Look::SUBSCRIPT,
        font: Some("Noto Serif".into()),
        size_tenths: Some(115),
        color: Some(ColorChoice::Named(NamedColor::Blue)),
        highlight: Some(ColorChoice::Exact(Rgb {
            red: 1,
            green: 2,
            blue: 255,
        })),
        style: Some(CharacterStyleRef::Custom(Id::generate())),
        link: Some("https://example.org/ä?a=\"1\"".into()),
        language: Some("fi".into()),
        object: Some(Arc::new(InlineObject {
            kind: "acme.ttrpg/dice".into(),
            data: json!({"roll": "2d6", "odds": 1.0, "deep": [null, {"x": -3}]}),
        })),
        annotations: [
            annotation(AnnotationRole::Range),
            annotation(AnnotationRole::Insertion),
            annotation(AnnotationRole::Deletion),
            annotation(AnnotationRole::Formatting),
        ]
        .into_iter()
        .collect(),
    }
}

fn every_part() -> Node {
    Node {
        attributes: Attributes::default().with("align", Some(json!("center"))),
        meta: Attributes::default().with("acme/note", Some(json!({"a": [1, 2.5]}))),
        annotations: every_mark().annotations,
        ..Node::paragraph(Text::marked("\u{fffc}", every_mark()))
            .styled(StyleRef::Custom(Id::generate()))
            .inside(Id::generate())
    }
}

#[test]
fn every_mark_keeps_its_value() {
    let marks = every_mark();
    assert_eq!(marks_from(through_text(&marks_value(&marks))), Ok(marks));
    for size_tenths in 0..=u16::MAX {
        let marks = Marks {
            size_tenths: Some(size_tenths),
            ..Marks::default()
        };
        assert_eq!(marks_from(through_text(&marks_value(&marks))), Ok(marks));
    }
}

#[test]
fn nodes_and_annotations_keep_every_part() {
    let unknown = Node::new(NodeKind::from_name("acme.ttrpg/portrait"), Content::Leaf);
    let table = Node::container(NodeKind::Table);
    for node in [every_part(), paragraph("line\n\u{0}🐉"), unknown, table] {
        assert_eq!(node_from(through_text(&node_value(&node))), Ok(node));
    }
    let full = Annotation {
        parent: Some(Id::generate()),
        former_look: Some(Arc::new(every_mark().look_only())),
        data: json!({"resolved": true}),
        created_ms: -5,
        ..comment()
    };
    for annotation in [comment(), full] {
        let written = through_text(&annotation_value(&annotation));
        assert_eq!(annotation_from(written), Ok(annotation));
    }
}

#[test]
fn every_operation_keeps_its_value() {
    let id = Id::generate();
    let offset = CharOffset(3);
    let text = Text::marked("a🐉", every_mark().without_object());
    let plain = Text::plain("ab");
    let node = Arc::new(every_part());
    let annotation = Arc::new(comment());
    let changed = Annotation {
        text: "".into(),
        ..comment()
    };
    assert_encoded(&Transaction::new(vec![
        Operation::InsertText {
            node: id,
            offset,
            text: text.clone(),
        },
        Operation::DeleteText {
            node: id,
            offset,
            text: text.clone(),
        },
        Operation::FormatText {
            node: id,
            offset,
            from: plain.runs().into(),
            to: text.runs().into(),
        },
        Operation::InsertNode {
            after: None,
            node: node.clone(),
        },
        Operation::RemoveNode {
            after: Some(id),
            node,
        },
        Operation::MoveNode {
            node: id,
            from_parent: None,
            from_after: Some(Id::generate()),
            to_parent: Some(Id::generate()),
            to_after: None,
        },
        Operation::SetStyle {
            node: id,
            from: StyleRef::Body,
            to: StyleRef::Heading(6),
        },
        Operation::SetAttribute {
            node: id,
            name: "x".into(),
            from: None,
            to: Some(Value::Null),
        },
        Operation::SetDetail {
            name: "title".into(),
            from: Some(json!("old")),
            to: None,
        },
        Operation::SetNodeAnnotations {
            node: id,
            from: AnnotationSet::default(),
            to: every_mark().annotations,
        },
        Operation::InsertAnnotation(annotation.clone()),
        Operation::RemoveAnnotation(annotation.clone()),
        Operation::ChangeAnnotation {
            from: annotation,
            to: Arc::new(changed),
        },
    ]));
}

#[test]
fn whatever_this_build_does_not_know_is_refused_and_not_dropped() {
    for marks in [
        json!({"glow": true}),
        json!({"marks": ["blink"]}),
        json!({"marks": ["superscript", "subscript"]}),
        json!({"marks": "bold"}),
        json!({"color": "#12"}),
        json!({"size": 11.55}),
        json!({"size": -1}),
        json!({"style": "custom:1"}),
        json!({"object": {"type": "x", "more": 1}}),
        json!({"object": {}}),
        json!({"annotations": ["owner:0198"]}),
        json!([]),
    ] {
        assert!(marks_from(marks.clone()).is_err(), "{marks}");
    }
    let mut node = node_value(&every_part());
    node["future"] = json!(1);
    assert!(node_from(node).is_err());
    let mut annotation = annotation_value(&comment());
    annotation["future"] = json!(1);
    assert!(annotation_from(annotation).is_err());
    for operations in [
        json!({}),
        json!([{"type": "mergeNodes"}]),
        json!([{"node": Id::NIL.to_string()}]),
        json!([{"type": "setDetail", "name": "a", "future": 1}]),
        json!([{"type": "insertText", "node": Id::NIL.to_string(), "offset": -1, "text": "a"}]),
        json!([{"type": "insertText", "node": Id::NIL.to_string(), "offset": 1}]),
        json!([{"type": "moveNode", "node": Id::NIL.to_string()}]),
    ] {
        assert!(operations_from(operations.clone()).is_err(), "{operations}");
    }
}

#[test]
fn formatting_that_does_not_fit_its_text_is_refused() {
    for runs in [
        json!([{"length": 1}]),
        json!([{"length": 3}]),
        json!([{"length": 2}, {"length": 0}]),
        json!([{"length": -2}]),
        json!([{}]),
        json!({}),
        Value::Null,
    ] {
        assert!(text_from("ab", Some(runs.clone())).is_err(), "{runs}");
    }
    let twice = format!("range:{}", Id::generate());
    assert!(annotations_from(Some(json!([twice, twice]))).is_err());
}

#[test]
fn errors_name_the_damaged_field_with_the_way_to_it() {
    let id = Id::NIL.to_string();
    let node = |part: Value| {
        let mut node = json!({"id": id, "kind": "paragraph", "text": "ab"});
        node.as_object_mut()
            .unwrap()
            .extend(part.as_object().unwrap().clone());
        node
    };
    for (part, path) in [
        (json!({"id": 7}), "id"),
        (json!({"kind": null}), "kind"),
        (json!({"parent": "x"}), "parent"),
        (json!({"style": "Loud"}), "style"),
        (json!({"attributes": []}), "attributes"),
        (json!({"meta": 1}), "meta"),
        (json!({"annotations": [1]}), "annotations"),
        (json!({"text": 5}), "text"),
        (json!({"children": []}), "children"),
        (json!({"runs": 1}), "runs"),
        (json!({"runs": [{"length": 0}]}), "runs.length"),
        (json!({"runs": [{"length": 2, "size": "x"}]}), "runs.size"),
        (
            json!({"runs": [{"length": 2, "object": {}}]}),
            "runs.object.type",
        ),
    ] {
        let error = node_from(node(part.clone())).unwrap_err();
        assert_eq!(error.path().join("."), path, "{part}");
        assert!(!error.is_unknown_field());
        let named = format!("the field “{path}” of a paragraph or container cannot be read");
        assert_eq!(error.to_string(), named);
        let inserted = json!([{"type": "insertNode", "after": null, "node": node(part)}]);
        let error = operations_from(inserted).unwrap_err();
        let named = format!("the field “node.{path}” of a change cannot be read");
        assert_eq!(error.to_string(), named);
    }
    let error = node_from(node(json!({"runs": [{"length": 2, "glow": 1}]}))).unwrap_err();
    assert!(error.is_unknown_field());
    assert_eq!(
        error.to_string(),
        "the field “runs.glow” of a paragraph or container is not known to this version"
    );
    let error = node_from(json!([])).unwrap_err();
    assert_eq!(error.path(), Vec::<String>::new());
    assert_eq!(error.to_string(), "a paragraph or container cannot be read");
    for (operation, path) in [
        (json!({"type": "glow"}), "type"),
        (json!({"type": "setDetail"}), "name"),
        (
            json!({"type": "insertText", "node": id, "offset": -1}),
            "offset",
        ),
        (
            json!({"type": "insertText", "node": id, "offset": 1}),
            "text",
        ),
        (
            json!({"type": "setStyle", "node": id, "from": "Body"}),
            "to",
        ),
        (
            json!({"type": "removeAnnotation", "annotation": {"id": id}}),
            "annotation.kind",
        ),
        (json!({"type": "removeAnnotation"}), "annotation"),
    ] {
        let error = operations_from(json!([operation.clone()])).unwrap_err();
        assert_eq!(error.path().join("."), path, "{operation}");
    }
    let mut annotation = annotation_value(&comment());
    annotation["formerLook"] = json!({"font": 7});
    let error = annotation_from(annotation).unwrap_err();
    assert_eq!(error.path(), ["formerLook", "font"]);
}
