use crate::documents::{annotation, runs};
use crate::sample::{CHAPTERS, chapter};
use sanat_core::{
    Annotation, AnnotationMark, AnnotationRole, AnnotationSet, Attributes, CharacterStyleRef,
    ColorChoice, Content, Document, DocumentParts, Id, InlineObject, Look, Marks, NamedColor, Node,
    NodeKind, Rgb, StyleRef,
};
use sanat_interchange::{Asset, Assets, IMAGE_OBJECT, from_json, to_json};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;

fn exported(name: &str) -> String {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/exported");
    let written_under_the_former_name = std::fs::read_to_string(folder.join(name)).unwrap();
    written_under_the_former_name.replacen("scribe-document", "sanat-document", 1)
}

fn id(number: u8) -> Id {
    Id::from_bytes([number; 16])
}

fn with_known_ids(document: &Document, source: &str, json: &str) -> String {
    let nodes = document.roots().iter().copied();
    std::iter::once(document.id())
        .chain(nodes)
        .map(|id| id.to_string())
        .filter(|id| !source.contains(id))
        .enumerate()
        .fold(json.to_owned(), |json, (number, made)| {
            json.replace(&made, &id(number as u8).to_string())
        })
}

fn every_role() -> AnnotationSet {
    let roles = [
        AnnotationRole::Range,
        AnnotationRole::Insertion,
        AnnotationRole::Deletion,
        AnnotationRole::Formatting,
    ];
    let marks = roles.into_iter().zip(200..);
    marks
        .map(|(role, number)| AnnotationMark {
            annotation: id(number),
            role,
        })
        .collect()
}

fn every_look() -> Marks {
    let look = Look::BOLD
        | Look::ITALIC
        | Look::UNDERLINE
        | Look::STRIKETHROUGH
        | Look::SMALL_CAPS
        | Look::ALL_CAPS
        | Look::SUPERSCRIPT;
    Marks {
        font: Some("Noto \"Serif\"".into()),
        size_tenths: Some(115),
        color: Some(ColorChoice::Named(NamedColor::Blue)),
        highlight: Some(ColorChoice::Exact(Rgb {
            red: 1,
            green: 2,
            blue: 255,
        })),
        style: Some(CharacterStyleRef::Custom(id(30))),
        language: Some("fi".into()),
        ..Marks::of(look)
    }
}

fn rich_document(asset: &str) -> Document {
    let object = InlineObject {
        kind: IMAGE_OBJECT.into(),
        data: json!({ "asset": asset, "odds": 1.0, "deep": [null, {"x": -3}] }),
    };
    let everything = Marks {
        link: Some("https://example.org/ä?a=\"1\"".into()),
        object: Some(Arc::new(object)),
        annotations: every_role(),
        ..every_look()
    };
    let bare = Marks {
        object: Some(Arc::new(InlineObject {
            kind: "acme.ttrpg/dice".into(),
            data: Value::Null,
        })),
        ..Marks::default()
    };
    let large = Marks {
        size_tenths: Some(240),
        style: Some(CharacterStyleRef::Strong),
        ..Marks::of(Look::SUBSCRIPT)
    };
    let text = runs(&[
        ("a\u{2028}b\u{2029}🐉\n\t\u{1}", Marks::default()),
        ("\u{FFFC}", everything),
        ("\u{FFFC}", bare),
        ("large", large),
    ]);
    let numbered = |number, node: Node| Node {
        id: id(number),
        ..node
    };
    let text = Node {
        attributes: Attributes::default()
            .with("spaceAfter", Some(json!(7.25)))
            .with("alignment", Some(json!("center"))),
        meta: Attributes::default().with("acme/note", Some(json!({"a": [1, 2.5]}))),
        annotations: every_role(),
        ..numbered(2, text).styled(StyleRef::Custom(id(31)))
    };
    let callout = numbered(3, Node::container(NodeKind::Callout));
    let portrait = Node::new(NodeKind::from_name("acme.ttrpg/portrait"), Content::Leaf);
    let inside = numbered(4, portrait).inside(callout.id);
    let empty = numbered(5, runs(&[]).styled(StyleRef::Heading(3)));
    let plain = Annotation {
        id: id(200),
        author: id(40),
        text: "".into(),
        ..annotation()
    };
    let full = Annotation {
        id: id(201),
        author: id(40),
        kind: "example.org/poll".into(),
        created_ms: -5,
        parent: Some(id(200)),
        text: "„why“\n\"text\"\u{2028}".into(),
        former_look: Some(Arc::new(every_look())),
        data: json!({"options": ["a", "b"], "votes": {"a": 2}}),
    };
    Document::from_parts(DocumentParts {
        annotations: vec![plain, full],
        details: Attributes::default()
            .with("title", Some(json!("A \"title\"")))
            .with("author", Some(json!("ä"))),
        ..DocumentParts::in_order(id(1), vec![text, callout, inside, empty])
    })
    .unwrap()
}

#[test]
fn the_sample_project_is_written_byte_for_byte_as_before() {
    for number in 1..=CHAPTERS {
        let source = chapter(number);
        let import = from_json(source.as_bytes()).unwrap();
        let json = to_json(&import.document, &import.assets);
        let json = with_known_ids(&import.document, &source, &json);
        assert_eq!(json, exported(&format!("chapter{number}.json")));
    }
}

#[test]
fn every_field_is_written_byte_for_byte_as_before() {
    let picture = Asset::image("image/png", b"foobar").unwrap();
    let document = rich_document(&picture.id());
    let assets = Assets::from([(picture.id(), picture)]);
    let json = to_json(&document, &assets);
    let former = exported("every_field.json");
    assert_eq!(json, former.replace("scribe.core/image", IMAGE_OBJECT));
    assert_eq!(from_json(json.as_bytes()).unwrap().document, document);
}
