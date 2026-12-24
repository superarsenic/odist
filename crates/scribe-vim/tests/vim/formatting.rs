use crate::host::{TestHost, run};
use scribe_core::{
    Alignment, InlineObject, ListItem, ListKind, Look, MarkRun, Marks, Node, OBJECT_CHARACTER,
    Selection, StyleRef, Text, attribute, edit,
};
use scribe_vim::{Engine, Mode};
use std::sync::Arc;

pub fn bold() -> Marks {
    Marks {
        look: Look::default().with(Look::BOLD),
        ..Marks::default()
    }
}

fn link() -> Marks {
    Marks {
        link: Some("https://example.org".into()),
        ..Marks::default()
    }
}

pub fn object() -> Marks {
    Marks {
        object: Some(Arc::new(InlineObject {
            kind: "scribe.core/thing".into(),
            data: serde_json::json!({ "n": 1 }),
        })),
        ..Marks::default()
    }
}

pub fn runs(parts: &[(&str, Marks)]) -> Text {
    let content: String = parts.iter().map(|(text, _)| *text).collect();
    let runs = parts
        .iter()
        .map(|(text, marks)| MarkRun {
            length: text.chars().count().try_into().unwrap(),
            marks: marks.clone(),
        })
        .collect();
    Text::from_runs(&content, runs).unwrap()
}

pub fn text_of(host: &TestHost, block: usize) -> Text {
    let node = host.document().block_at(block).unwrap();
    node.text().unwrap().clone()
}

#[test]
fn removing_lines_keeps_the_style_of_the_remaining_paragraph() {
    let mut host = TestHost::of(vec![
        Node::paragraph(Text::plain("Head")).styled(StyleRef::Heading(1)),
        Node::paragraph(Text::plain("aaaa bbbb cccc ")),
    ]);
    host.display_line_length = 5;
    let mut engine = Engine::default();
    let style = |host: &TestHost| host.document().block_at(0).unwrap().style;
    assert_eq!(run(&mut host, &mut engine, "Vjd"), "|bbbb cccc ");
    assert_eq!(style(&host), StyleRef::Body);
    assert_eq!(run(&mut host, &mut engine, "u"), "|Head\naaaa bbbb cccc ");
    assert_eq!(style(&host), StyleRef::Heading(1));
}

#[test]
fn changing_case_keeps_formatting_and_objects() {
    let sign = OBJECT_CHARACTER.to_string();
    let written = |letters: [&str; 3]| {
        runs(&[
            (letters[0], bold()),
            (letters[1], Marks::default()),
            (&sign, object()),
            (letters[2], Marks::default()),
        ])
    };
    for (keys, expected) in [("4~", ["A", "B", "Cd"]), ("gUU", ["A", "B", "CD"])] {
        let mut host = TestHost::of(vec![Node::paragraph(written(["a", "b", "cd"]))]);
        run(&mut host, &mut Engine::default(), keys);
        assert_eq!(text_of(&host, 0), written(expected), "{keys}");
    }
}

#[test]
fn clearing_formatting_keeps_links_and_text() {
    let bold_link = Marks {
        link: link().link,
        ..bold()
    };
    let paragraph = |text: &str| {
        let mut node = Node::paragraph(runs(&[(text, bold_link.clone())]));
        let centred = Alignment::Center.to_attribute();
        node.attributes = node.attributes.with(attribute::ALIGNMENT, centred);
        node
    };
    let start = || {
        let mut host = TestHost::of(vec![paragraph("one two"), paragraph("three")]);
        host.go_to(1, 2);
        host
    };
    let is_centred = |host: &TestHost, block: usize| {
        let node = host.document().block_at(block).unwrap();
        node.attributes.get(attribute::ALIGNMENT).is_some()
    };
    let mut host = start();
    let mut engine = Engine::default();
    assert_eq!(run(&mut host, &mut engine, "=="), "one two\nth|ree");
    assert_eq!(text_of(&host, 1), runs(&[("three", link())]));
    assert_eq!(text_of(&host, 0), runs(&[("one two", bold_link.clone())]));
    assert!(is_centred(&host, 0) && !is_centred(&host, 1));
    run(&mut host, &mut engine, "u");
    assert_eq!(text_of(&host, 1), runs(&[("three", bold_link.clone())]));
    assert!(is_centred(&host, 1));

    let mut host = start();
    run(&mut host, &mut engine, "gg0=wj.");
    let half = runs(&[("one ", link()), ("two", bold_link.clone())]);
    assert_eq!(text_of(&host, 0), half);
    assert_eq!(text_of(&host, 1), runs(&[("three", link())]));
    assert!(is_centred(&host, 0));

    let mut host = start();
    run(&mut host, &mut engine, "ggVG=");
    assert_eq!(text_of(&host, 0), runs(&[("one two", link())]));
    assert_eq!(text_of(&host, 1), runs(&[("three", link())]));
    assert!(!is_centred(&host, 0) && !is_centred(&host, 1));
}

#[test]
fn replace_mode_brings_formatting_back_and_never_undoes_other_edits() {
    let original = runs(&[("a", bold()), ("bc", Marks::default())]);
    let mut host = TestHost::of(vec![Node::paragraph(original.clone())]);
    let mut engine = Engine::default();
    run(&mut host, &mut engine, "RX<BS>");
    assert_eq!(text_of(&host, 0), original);
    run(&mut host, &mut engine, "XY");
    let start = Selection::at(host.at(0, 0));
    host.edit(&mut engine, |document| {
        edit::insert_text(document, start, "--")
    });
    host.go_to(0, 4);
    run(&mut host, &mut engine, "<BS>");
    assert_eq!(text_of(&host, 0).as_str(), "--XYc");
}

#[test]
fn replace_mode_keeps_line_breaks() {
    let mut host = TestHost::new("|a\u{2028}b");
    let mut engine = Engine::default();
    assert_eq!(run(&mut host, &mut engine, "RXYZ"), "XYZ|\u{2028}b");
    assert_eq!(engine.mode(), Mode::Replace);
}

#[test]
fn opened_lines_continue_a_list() {
    let item = ListItem::new(ListKind::Bullet, 2);
    let mut node = Node::paragraph(Text::plain("one"));
    let list = Some(item.to_attribute());
    node.attributes = node.attributes.with(attribute::LIST, list);
    for keys in ["oa<Esc>", "Oa<Esc>"] {
        let mut host = TestHost::of(vec![node.clone(), Node::paragraph(Text::plain("two"))]);
        run(&mut host, &mut Engine::default(), keys);
        let list = |block: usize| host.document().block_at(block).unwrap().list();
        let items = [Some(item), Some(item), None];
        assert_eq!([list(0), list(1), list(2)], items, "{keys}");
    }
}

#[test]
fn a_line_opened_below_a_heading_is_body_text() {
    let heading = Node::paragraph(Text::plain("One")).styled(StyleRef::Heading(1));
    let mut host = TestHost::of(vec![heading]);
    assert_eq!(
        run(&mut host, &mut Engine::default(), "otext<Esc>"),
        "One\ntex|t"
    );
    assert_eq!(host.document().block_at(1).unwrap().style, StyleRef::Body);
}
