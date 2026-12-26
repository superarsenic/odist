use crate::documents::{annotation, broken_line, build, documents, marked, paragraph, runs};
use proptest::prelude::*;
use sanat_core::{
    Attributes, Content, Document, DocumentParts, Id, InlineObject, Look, MarkRun, Marks, Node,
    NodeKind, StructureError, StyleRef, Text,
};
use sanat_interchange::{Asset, Assets, ImportError, JSON_VERSION, from_json, to_json};
use serde_json::json;
use std::sync::Arc;

fn written(document: &Document) -> String {
    to_json(document, &Assets::new())
}

fn read(json: &str) -> Result<Document, ImportError> {
    from_json(json.as_bytes()).map(|import| import.document)
}

fn changed(json: &str, from: &str, to: &str) -> String {
    assert!(json.contains(from), "{from} in {json}");
    json.replacen(from, to, 1)
}

proptest! {
    #[test]
    fn any_document_survives(document in documents()) {
        let json = written(&document);
        let again = read(&json);
        prop_assert_eq!(again.as_ref(), Ok(&document));
        prop_assert_eq!(written(&again.unwrap()), json);
    }
}

#[test]
fn each_field_has_its_line_so_that_versions_can_be_compared() {
    let table = Node::container(NodeKind::Table);
    let row = Node::container(NodeKind::Row).inside(table.id);
    let cell = Node::container(NodeKind::Cell).inside(row.id);
    let heading = runs(&[("Hi", Marks::of(Look::BOLD)), (" you", Marks::default())]);
    let mut heading = heading.styled(StyleRef::Heading(1));
    heading.attributes = Attributes::default().with("alignment", Some(json!("center")));
    let text = paragraph(&broken_line()).inside(cell.id);
    let [first, second, third, fourth, fifth] = [heading.id, table.id, row.id, cell.id, text.id];
    let parts = DocumentParts {
        details: Attributes::default().with("title", Some(json!("A"))),
        ..DocumentParts::in_order(Id::generate(), vec![heading, table, row, cell, text])
    };
    let document = Document::from_parts(parts).unwrap();
    let expected = format!(
        r#"{{
  "format": "sanat-document",
  "version": 100,
  "id": "{}",
  "details": {{
    "title": "A"
  }},
  "nodes": [
    {{
      "id": "{first}",
      "kind": "paragraph",
      "style": "Heading 1",
      "attributes": {{"alignment":"center"}},
      "text": "Hi you",
      "runs": [
        {{"length": 2, "marks": ["bold"]}},
        {{"length": 4}}
      ]
    }},
    {{
      "id": "{second}",
      "kind": "table"
    }},
    {{
      "id": "{third}",
      "kind": "row",
      "parent": "{second}"
    }},
    {{
      "id": "{fourth}",
      "kind": "cell",
      "parent": "{third}"
    }},
    {{
      "id": "{fifth}",
      "kind": "paragraph",
      "parent": "{fourth}",
      "text": "one\u2028two"
    }}
  ]
}}
"#,
        document.id()
    );
    assert_eq!(written(&document), expected);
    assert_eq!(read(&expected), Ok(document));
}

#[test]
fn content_that_would_be_lost_or_invented_is_refused() {
    let json = written(&build(vec![marked("ab", Marks::of(Look::BOLD))]));
    for (from, to) in [
        ("\"kind\": \"paragraph\"", "\"kind\": 4"),
        ("\"kind\": \"paragraph\"", "\"kind\": \"\""),
        ("\"kind\": \"paragraph\"", "\"kind\": \"table\""),
        (
            "\"kind\": \"paragraph\"",
            "\"kind\": \"paragraph\", \"glow\": 1",
        ),
        (
            "\"kind\": \"paragraph\"",
            "\"kind\": \"paragraph\", \"style\": \"Epigraph\"",
        ),
        (
            "\"kind\": \"paragraph\"",
            "\"kind\": \"paragraph\", \"parent\": \"nope\"",
        ),
        (
            "\"kind\": \"paragraph\"",
            "\"kind\": \"paragraph\", \"attributes\": []",
        ),
        (
            "\"kind\": \"paragraph\"",
            "\"kind\": \"paragraph\", \"annotations\": 7",
        ),
        ("\"text\": \"ab\",", ""),
        ("\"text\": \"ab\"", "\"text\": 5"),
        ("\"text\": \"ab\"", "\"text\": \"abc\""),
        ("\"length\": 2", "\"length\": 1"),
        ("\"length\": 2", "\"length\": 0"),
        ("\"length\": 2", "\"length\": -2"),
        ("\"length\": 2", "\"length\": 4294967298"),
        ("\"length\": 2", "\"length\": 2, \"glow\": true"),
        ("\"length\": 2", "\"length\": 2, \"font\": 5"),
        ("\"length\": 2", "\"length\": 2, \"size\": 14.55"),
        ("\"length\": 2", "\"length\": 2, \"size\": -1"),
        ("\"length\": 2", "\"length\": 2, \"size\": 7000"),
        ("\"length\": 2", "\"length\": 2, \"color\": \"reddish\""),
        ("\"length\": 2", "\"length\": 2, \"style\": \"Loud\""),
        ("\"length\": 2", "\"length\": 2, \"object\": {\"data\": {}}"),
        (
            "\"length\": 2",
            "\"length\": 2, \"object\": {\"type\": \"a\"}",
        ),
        ("[\"bold\"]", "\"bold\""),
        ("[\"bold\"]", "[\"blink\"]"),
        ("[\"bold\"]", "[\"bold\", \"bold\"]"),
        ("[\"bold\"]", "[\"superscript\", \"subscript\"]"),
        ("\"id\"", "\"title\": 1, \"id\""),
        ("\"id\": \"", "\"id\": \"x"),
        ("\"version\": 100", "\"version\": 99"),
        ("\"version\": 100", "\"version\": 101"),
        ("\"version\": 100", "\"version\": \"100\""),
        ("\"version\": 100,", ""),
        ("\"nodes\"", "\"nodes\": [], \"others\""),
        ("sanat-document", "other"),
    ] {
        let damaged = changed(&json, from, to);
        let error = read(&damaged).expect_err(&damaged);
        assert!(!error.to_string().is_empty());
    }
    for json in ["", "not json", "[]", "{}", "7"] {
        assert!(read(json).is_err(), "{json}");
    }
    assert_eq!(from_json(b"\xff\xfe"), Err(ImportError::NotJson));
}

#[test]
fn errors_say_which_paragraph_and_version() {
    let json = written(&build(vec![paragraph("one"), paragraph("two")]));
    let damaged = changed(&json, "\"text\": \"two\"", "\"text\": 2");
    assert_eq!(
        read(&damaged).unwrap_err().to_string(),
        "paragraph 2: its text cannot be read"
    );
    let newer = changed(&json, "\"version\": 100", "\"version\": 101");
    assert_eq!(
        read(&newer),
        Err(ImportError::UnknownVersion(JSON_VERSION + 1))
    );
}

#[test]
fn the_validator_decides_about_the_structure() {
    let callout = Node::container(NodeKind::Callout);
    let inside = paragraph("inside").inside(callout.id);
    let ids = [callout.id.to_string(), inside.id.to_string()];
    let json = written(&build(vec![paragraph("x"), callout, inside]));
    let misplaced = changed(&json, "\"callout\"", "\"row\"");
    assert!(matches!(
        read(&misplaced),
        Err(ImportError::Structure(StructureError::MisplacedNode(_)))
    ));
    let parent = format!("\"parent\": \"{}\"", ids[0]);
    let circular = format!("\"parent\": \"{}\"", ids[1]);
    for damaged in [
        changed(&json, &parent, &circular),
        changed(
            &json,
            &parent,
            &format!("\"parent\": \"{}\"", Id::generate()),
        ),
        changed(
            &json,
            &format!("\"id\": \"{}\"", ids[1]),
            &format!("\"id\": \"{}\"", ids[0]),
        ),
    ] {
        assert!(
            matches!(read(&damaged), Err(ImportError::Structure(_))),
            "{damaged}"
        );
    }
}

#[test]
fn nesting_is_limited() {
    let nested = |depth: usize| {
        let ids: Vec<Id> = (0..=depth).map(|_| Id::generate()).collect();
        let mut nodes: Vec<String> = ids
            .windows(2)
            .map(|pair| {
                let (parent, id) = (pair[0], pair[1]);
                format!(r#"{{"id":"{id}","kind":"callout","parent":"{parent}"}}"#)
            })
            .collect();
        nodes.push(format!(
            r#"{{"id":"{}","kind":"paragraph","parent":"{}","text":""}}"#,
            Id::generate(),
            ids[depth]
        ));
        nodes.insert(0, format!(r#"{{"id":"{}","kind":"callout"}}"#, ids[0]));
        let id = Id::generate();
        format!(
            r#"{{"format":"sanat-document","version":100,"id":"{id}","nodes":[{}]}}"#,
            nodes.join(",")
        )
    };
    assert!(read(&nested(63)).is_ok());
    for depth in [64, 20_000] {
        assert!(matches!(
            read(&nested(depth)),
            Err(ImportError::Structure(StructureError::TooDeep(_)))
        ));
    }
    let deep = "[".repeat(100_000);
    let json = format!(r#"{{"format":"sanat-document","version":100,"x":{deep}"#);
    assert_eq!(read(&json), Err(ImportError::NotJson));
}

#[test]
fn annotations_and_their_records_are_kept_and_checked() {
    let record = sanat_core::Annotation {
        kind: "example.org/poll".into(),
        text: "„quoted“\n\"text\"".into(),
        former_look: Some(Arc::new(Marks::of(Look::BOLD))),
        data: json!({"options": ["a", "b"], "votes": {"a": 2}}),
        ..annotation()
    };
    let mark = sanat_core::AnnotationMark {
        annotation: record.id,
        role: sanat_core::AnnotationRole::Range,
    };
    let marks = Marks {
        annotations: [mark].into_iter().collect(),
        ..Marks::default()
    };
    let parts = DocumentParts {
        annotations: vec![record],
        ..DocumentParts::in_order(Id::generate(), vec![marked("one", marks)])
    };
    let document = Document::from_parts(parts).unwrap();
    let json = written(&document);
    assert_eq!(read(&json), Ok(document));
    for (from, to) in [
        ("range:", "nonsense:"),
        ("range:", ""),
        ("\"kind\": \"example.org/poll\"", "\"kind\": \"\""),
        ("\"created\": ", "\"created\": \"x\", \"old\": "),
        ("\"author\"", "\"writer\""),
        ("\"data\": {", "\"data\": [], \"x\": {"),
        ("\"formerLook\": {", "\"formerLook\": {\"link\": \"a\", "),
    ] {
        assert!(read(&changed(&json, from, to)).is_err(), "{to}");
    }
}

fn picture_of(asset: &str) -> Document {
    let mut image = Node::new(NodeKind::Image, Content::Leaf);
    image.attributes = Attributes::default().with("asset", Some(json!(asset)));
    build(vec![paragraph("one"), image])
}

#[test]
fn pictures_come_along_with_their_bytes() {
    let picture = Asset::image("image/png", b"foobar").unwrap();
    let other = Asset::image("image/gif", b"\0\x01\x02\xFF").unwrap();
    let object = InlineObject {
        kind: sanat_interchange::IMAGE_OBJECT.into(),
        data: json!({ "asset": other.id() }),
    };
    let run = MarkRun {
        length: 1,
        marks: Marks {
            object: Some(Arc::new(object)),
            ..Marks::default()
        },
    };
    let inline = Node::paragraph(Text::from_runs("\u{FFFC}", vec![run]).unwrap());
    let unused = Asset::image("image/webp", b"unused").unwrap();
    let all = [picture.clone(), other.clone(), unused];
    let assets: Assets = all.into_iter().map(|asset| (asset.id(), asset)).collect();

    let document = picture_of(&picture.id());
    let json = to_json(&document, &assets);
    let import = from_json(json.as_bytes()).unwrap();
    assert_eq!(import.document, document);
    assert_eq!(
        import.assets,
        Assets::from([(picture.id(), picture.clone())])
    );
    for (from, to) in [
        ("Zm9vYmFy", "Zm9vYmFz"),
        ("Zm9vYmFy", "Zm9"),
        ("image/png", "text/html"),
        ("\"data\"", "\"bytes\""),
        ("\"assets\": {", "\"assets\": 3, \"x\": {"),
    ] {
        let damaged = changed(&json, from, to);
        assert_eq!(
            from_json(damaged.as_bytes()),
            Err(ImportError::Asset),
            "{to}"
        );
    }

    let inline = to_json(&build(vec![inline]), &assets);
    let import = from_json(inline.as_bytes()).unwrap();
    assert_eq!(import.assets, Assets::from([(other.id(), other)]));
}

#[test]
fn whole_numbers_beyond_64_bits_become_the_nearest_decimal_number() {
    let json = written(&picture_of("x"));
    let large = changed(
        &json,
        "\"asset\":\"x\"",
        "\"asset\":12345678901234567890123",
    );
    let document = read(&large).unwrap();
    let value = document
        .block_at(1)
        .unwrap()
        .attributes
        .get("asset")
        .cloned();
    assert_eq!(value, Some(json!(12345678901234567890123.0)));
}

#[test]
fn errors_name_the_damaged_part() {
    let json = written(&build(vec![marked("ab", Marks::of(Look::BOLD))]));
    let kind = "\"kind\": \"paragraph\"";
    for (from, to, problem) in [
        (
            "\"length\": 2",
            "\"length\": 1",
            "its formatting cannot be read",
        ),
        ("\"text\": \"ab\"", "\"text\": 5", "its text cannot be read"),
        (
            kind,
            "\"parent\": \"nope\", \"kind\": \"paragraph\"",
            "its parent cannot be read",
        ),
        (
            kind,
            "\"style\": \"Loud\", \"kind\": \"paragraph\"",
            "its style is unknown",
        ),
        (kind, "\"glow\": 1", "its kind cannot be read"),
        (
            kind,
            "\"author\": 1, \"kind\": \"paragraph\"",
            "it has a field that this build does not know",
        ),
        (
            kind,
            "\"children\": [], \"kind\": \"paragraph\"",
            "it has a field that this build does not know",
        ),
    ] {
        let error = read(&changed(&json, from, to)).unwrap_err();
        assert_eq!(error.to_string(), format!("paragraph 1: {problem}"));
    }
}

#[test]
fn children_are_told_by_their_parents_only() {
    let callout = Node::container(NodeKind::Callout);
    let inside = paragraph("inside").inside(callout.id);
    let child = inside.id;
    let json = written(&build(vec![paragraph("x"), callout, inside]));
    let listed = format!("\"kind\": \"callout\", \"children\": [\"{child}\"]");
    let error = read(&changed(&json, "\"kind\": \"callout\"", &listed)).unwrap_err();
    assert_eq!(
        error.to_string(),
        "paragraph 2: it has a field that this build does not know"
    );
}

#[test]
fn an_export_with_the_former_name_of_the_format_is_read() {
    let document = build(vec![paragraph("one")]);
    let former = changed(&written(&document), "sanat-document", "scribe-document");
    assert_eq!(read(&former), Ok(document));
}
