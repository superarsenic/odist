use proptest::prelude::*;
use scribe_core::{
    Annotation, AnnotationMark, AnnotationRole, AnnotationSet, Attributes, CharacterStyleRef,
    ColorChoice, Content, Document, DocumentParts, Id, InlineObject, LINE_BREAK, Look, MarkRun,
    Marks, NamedColor, Node, NodeKind, OBJECT_CHARACTER, Rgb, StyleRef, Text,
};
use serde_json::{Map, Value, json};
use std::sync::Arc;

const TEXT: &str =
    "[ab \"\\\\/\t\n\r\u{1}\u{1f}\u{7f}{}\\[\\]:,é\u{2028}\u{2029}\u{FFFF}😀中]{0,8}";

pub fn paragraph(text: &str) -> Node {
    Node::paragraph(Text::plain(text))
}

pub fn marked(text: &str, marks: Marks) -> Node {
    Node::paragraph(Text::marked(text, marks))
}

pub fn build(nodes: Vec<Node>) -> Document {
    Document::from_parts(DocumentParts::in_order(Id::generate(), nodes)).unwrap()
}

pub fn annotation() -> Annotation {
    Annotation {
        id: Id::generate(),
        kind: "comment".into(),
        author: Id::generate(),
        created_ms: 1_766_448_000_000,
        parent: None,
        text: "why?".into(),
        former_look: None,
        data: Value::Null,
    }
}

fn ids() -> impl Strategy<Value = Id> {
    any::<[u8; 16]>().prop_map(Id::from_bytes)
}

fn values() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::from),
        any::<i64>().prop_map(Value::from),
        any::<u64>().prop_map(Value::from),
        prop::num::f64::NORMAL.prop_map(Value::from),
        TEXT.prop_map(Value::from),
    ];
    leaf.prop_recursive(3, 12, 4, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..4).prop_map(Value::from),
            prop::collection::vec((TEXT, inner), 0..4)
                .prop_map(|entries| entries.into_iter().collect::<Map<_, _>>().into()),
        ]
    })
}

fn attributes() -> impl Strategy<Value = Attributes> {
    let name = prop_oneof![Just("alignment".to_owned()), Just("list".to_owned()), TEXT];
    let entries = prop::collection::vec((name, values()), 0..3);
    prop_oneof![
        2 => Just(Attributes::default()),
        1 => entries.prop_map(|entries| entries.into_iter().collect()),
    ]
}

fn annotation_sets() -> impl Strategy<Value = AnnotationSet> {
    let role = prop::sample::select(vec![
        AnnotationRole::Range,
        AnnotationRole::Insertion,
        AnnotationRole::Deletion,
        AnnotationRole::Formatting,
    ]);
    let mark = (ids(), role).prop_map(|(annotation, role)| AnnotationMark { annotation, role });
    prop::collection::vec(mark, 0..3).prop_map(|marks| marks.into_iter().collect())
}

fn colors() -> impl Strategy<Value = ColorChoice> {
    let exact = any::<(u8, u8, u8)>().prop_map(|(red, green, blue)| Rgb { red, green, blue });
    prop_oneof![
        prop::sample::select(NamedColor::ALL.to_vec()).prop_map(ColorChoice::Named),
        exact.prop_map(ColorChoice::Exact),
    ]
}

fn looks() -> impl Strategy<Value = Marks> {
    let all = vec![
        Look::BOLD,
        Look::ITALIC,
        Look::UNDERLINE,
        Look::ALL_CAPS,
        Look::SMALL_CAPS,
        Look::STRIKETHROUGH,
        Look::SUPERSCRIPT,
        Look::SUBSCRIPT,
    ];
    let look = prop::sample::subsequence(all, 0..=8)
        .prop_map(|looks| looks.into_iter().fold(Look::default(), Look::with));
    let style = prop_oneof![
        Just(CharacterStyleRef::Emphasis),
        Just(CharacterStyleRef::Strong),
        Just(CharacterStyleRef::Code),
        ids().prop_map(CharacterStyleRef::Custom),
    ];
    let shared = |text: Option<String>| text.map(Arc::from);
    (
        look,
        prop::option::of(TEXT),
        any::<Option<u16>>(),
        prop::option::of(colors()),
        prop::option::of(colors()),
        prop::option::of(style),
        prop::option::of(TEXT),
    )
        .prop_map(
            move |(look, font, size_tenths, color, highlight, style, language)| Marks {
                look,
                font: shared(font),
                size_tenths,
                color,
                highlight,
                style,
                language: shared(language),
                ..Marks::default()
            },
        )
}

fn texts() -> impl Strategy<Value = Text> {
    let object = (TEXT, values()).prop_map(|(kind, data)| InlineObject {
        kind: kind.into(),
        data,
    });
    let run = (
        TEXT,
        looks(),
        prop::option::of(TEXT),
        prop::option::of(object),
        annotation_sets(),
    );
    let run = run.prop_map(|(text, looks, link, object, annotations)| {
        let marks = Marks {
            link: link.map(Arc::from),
            object: object.map(Arc::new),
            annotations,
            ..looks
        };
        match marks.object {
            Some(_) => Text::marked(&OBJECT_CHARACTER.to_string(), marks),
            None => Text::marked(&text, marks),
        }
    });
    let plain = TEXT.prop_map(|text| Text::plain(&text));
    prop::collection::vec(prop_oneof![run, plain], 0..5).prop_map(|parts| {
        let parts = parts.iter();
        parts.fold(Text::default(), |text, part| text.joined(part))
    })
}

fn styles() -> impl Strategy<Value = StyleRef> {
    prop_oneof![
        3 => Just(StyleRef::Body),
        1 => (1_u8..=6).prop_map(StyleRef::Heading),
        1 => prop::sample::select(vec![
            StyleRef::Title,
            StyleRef::Subtitle,
            StyleRef::Caption,
            StyleRef::Quote,
            StyleRef::Footnote,
        ]),
        1 => ids().prop_map(StyleRef::Custom),
    ]
}

#[derive(Clone, Debug)]
struct Tree {
    node: Node,
    children: Vec<Self>,
}

impl Tree {
    fn collect(self, parent: Option<Id>, nodes: &mut Vec<Node>) {
        let id = self.node.id;
        nodes.push(self.node.inside(parent));
        for child in self.children {
            child.collect(Some(id), nodes);
        }
    }
}

fn holding(kind: NodeKind, children: Vec<Tree>) -> Tree {
    Tree {
        node: Node::container(kind),
        children,
    }
}

fn decorated(tree: impl Strategy<Value = Tree>) -> impl Strategy<Value = Tree> {
    let fields = (styles(), attributes(), attributes(), annotation_sets());
    (tree, fields).prop_map(|(tree, (style, attributes, meta, annotations))| Tree {
        node: Node {
            style,
            attributes,
            meta,
            annotations,
            ..tree.node
        },
        children: tree.children,
    })
}

fn blocks() -> impl Strategy<Value = Tree> {
    let leaf = |node: Node| Tree {
        node,
        children: Vec::new(),
    };
    let unknown = || NodeKind::from_name("acme.ttrpg/portrait");
    let leaves = prop_oneof![
        5 => texts().prop_map(Node::paragraph),
        1 => texts().prop_map(move |text| Node::new(unknown(), Content::Text(text))),
        1 => Just(()).prop_map(|()| Node::new(NodeKind::Image, Content::Leaf)),
        1 => Just(()).prop_map(|()| Node::horizontal_line()),
        1 => Just(()).prop_map(move |()| Node::new(unknown(), Content::Leaf)),
    ];
    decorated(leaves.prop_map(leaf)).prop_recursive(3, 16, 3, move |inner| {
        let children = prop::collection::vec(inner.clone(), 1..3);
        let cell =
            (texts(), prop::collection::vec(inner, 0..2)).prop_map(move |(text, mut held)| {
                held.insert(0, leaf(Node::paragraph(text)));
                holding(NodeKind::Cell, held)
            });
        let row = prop::collection::vec(decorated(cell), 1..3);
        let row = decorated(row.prop_map(|cells| holding(NodeKind::Row, cells)));
        let table = prop::collection::vec(row, 1..3);
        prop_oneof![
            decorated(
                children
                    .clone()
                    .prop_map(|held| holding(NodeKind::Callout, held))
            ),
            decorated(
                children.prop_map(|held| {
                    holding(NodeKind::from_name("acme.ttrpg/statblock"), held)
                })
            ),
            decorated(table.prop_map(|rows| holding(NodeKind::Table, rows))),
        ]
    })
}

fn records() -> impl Strategy<Value = Annotation> {
    let data = prop_oneof![
        Just(Value::Null),
        Just(json!({})),
        values().prop_map(|value| json!({ "value": value })),
    ];
    let kind = "[a-z\"/é]{1,6}";
    let fields = (any::<i64>(), prop::option::of(ids()), TEXT);
    (kind, fields, prop::option::of(looks()), data).prop_map(
        |(kind, (created_ms, parent, text), look, data)| Annotation {
            kind: kind.into(),
            created_ms,
            parent,
            text: text.into(),
            former_look: look.map(Arc::new),
            data,
            ..annotation()
        },
    )
}

pub fn documents() -> impl Strategy<Value = Document> {
    let notes = prop::collection::vec(prop::collection::vec(blocks(), 1..3), 0..3);
    let body = prop::collection::vec(blocks(), 1..5);
    let annotations = prop::collection::vec(records(), 0..3);
    (body, notes, annotations, attributes()).prop_map(|(mut roots, notes, annotations, details)| {
        let notes = notes
            .into_iter()
            .map(|held| holding(NodeKind::Footnote, held));
        let notes: Vec<Tree> = notes.collect();
        if !notes.is_empty() {
            roots.push(holding(NodeKind::Notes, notes));
        }
        let mut nodes = Vec::new();
        for root in roots {
            root.collect(None, &mut nodes);
        }
        Document::from_parts(DocumentParts {
            annotations,
            details,
            ..DocumentParts::in_order(Id::generate(), nodes)
        })
        .unwrap()
    })
}

pub fn runs(parts: &[(&str, Marks)]) -> Node {
    let content: String = parts.iter().map(|(text, _)| *text).collect();
    let runs = parts.iter().map(|(text, marks)| MarkRun {
        length: text.chars().count() as u32,
        marks: marks.clone(),
    });
    Node::paragraph(Text::from_runs(&content, runs.collect()).unwrap())
}

pub fn broken_line() -> String {
    format!("one{LINE_BREAK}two")
}
