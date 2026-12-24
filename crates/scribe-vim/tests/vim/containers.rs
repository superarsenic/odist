use crate::host::{TestHost, run};
use scribe_core::{Node, NodeKind, StyleRef, Text};
use scribe_vim::{Engine, Mode};

pub fn paragraph(text: &str) -> Node {
    Node::paragraph(Text::plain(text))
}

pub fn table(cells: [&str; 4]) -> Vec<Node> {
    let table = Node::container(NodeKind::Table);
    let mut nodes = Vec::new();
    for texts in cells.chunks(2) {
        let row = Node::container(NodeKind::Row).inside(table.id);
        for text in texts {
            let cell = Node::container(NodeKind::Cell).inside(row.id);
            nodes.push(paragraph(text).inside(cell.id));
            nodes.push(cell);
        }
        nodes.push(row);
    }
    nodes.push(table);
    nodes
}

pub fn with_tables() -> TestHost {
    let mut nodes = vec![paragraph("one")];
    nodes.extend(table(["aaa", "bbb", "ccc", "ddd"]));
    nodes.push(paragraph("two"));
    nodes.push(paragraph("three"));
    nodes.extend(table(["eee", "fff", "ggg", "hhh"]));
    TestHost::of(nodes)
}

pub fn with_callout() -> TestHost {
    let callout = Node::container(NodeKind::Callout);
    TestHost::of(vec![
        paragraph("one"),
        paragraph("two (x)").inside(callout.id),
        paragraph("three").inside(callout.id),
        callout,
        paragraph("four"),
    ])
}

fn selected_after(host: &mut TestHost, keys: &str) -> (String, Mode) {
    let mut engine = Engine::default();
    run(host, &mut engine, keys);
    let text = host.document().selected_text(host.selection);
    (text, engine.mode())
}

#[test]
fn from_table_to_table() {
    let mut host = with_tables();
    let mut engine = Engine::default();
    for (keys, block) in [
        ("]t", 1),
        ("]t", 7),
        ("]t", 7),
        ("[t", 1),
        ("gg2]t", 7),
        ("G[t", 7),
    ] {
        run(&mut host, &mut engine, keys);
        assert_eq!(host.block(), block, "{keys}");
    }
}

#[test]
fn the_cell_and_the_whole_table() {
    let mut host = with_tables();
    host.go_to(2, 1);
    let inside = selected_after(&mut host, "vic");
    assert_eq!(inside, ("bbb".to_owned(), Mode::Visual));
    host.go_to(2, 1);
    let around = selected_after(&mut host, "vac");
    assert_eq!(around, ("aaa\nbbb\nccc\nddd".to_owned(), Mode::VisualLine));
    host.go_to(0, 0);
    assert_eq!(selected_after(&mut host, "vic").0, "o");
}

#[test]
fn the_callout_where_no_bracket_encloses_the_cursor() {
    let mut host = with_callout();
    host.go_to(1, 5);
    assert_eq!(selected_after(&mut host, "vib").0, "x");
    host.go_to(2, 0);
    let inside = selected_after(&mut host, "vib");
    assert_eq!(inside, ("two (x)\nthree".to_owned(), Mode::Visual));
    host.go_to(2, 0);
    let around = selected_after(&mut host, "vab");
    assert_eq!(around, ("two (x)\nthree".to_owned(), Mode::VisualLine));
    host.go_to(3, 0);
    assert_eq!(selected_after(&mut host, "vib").0, "f");
}

#[test]
fn a_section_inside_a_callout_ends_with_the_headings_after_it() {
    let callout = Node::container(NodeKind::Callout);
    let heading = |text, level| paragraph(text).styled(StyleRef::heading(level));
    let mut host = TestHost::of(vec![
        heading("Outer", 2),
        heading("Boxed", 1).inside(callout.id),
        paragraph("in the box").inside(callout.id),
        callout,
        paragraph("after"),
        heading("Next", 3),
        paragraph("last"),
    ]);
    host.go_to(2, 0);
    assert_eq!(
        selected_after(&mut host, "vah").0,
        "Boxed\nin the box\nafter"
    );
    host.go_to(0, 0);
    assert_eq!(
        selected_after(&mut host, "vah").0,
        "Outer\nBoxed\nin the box\nafter\nNext\nlast"
    );
}

#[test]
fn a_section_ends_before_the_notes() {
    let notes = Node::container(NodeKind::Notes);
    let footnote = Node::container(NodeKind::Footnote).inside(notes.id);
    let mut host = TestHost::of(vec![
        paragraph("Title").styled(StyleRef::Heading(1)),
        paragraph("text"),
        paragraph("a note").inside(footnote.id),
        footnote,
        notes,
    ]);
    assert_eq!(selected_after(&mut host, "vah").0, "Title\ntext");
}

#[test]
fn callout_objects_work_with_operators() {
    let mut host = with_callout();
    let mut engine = Engine::default();
    let texts = |host: &TestHost| host.document().plain_text();
    host.go_to(1, 5);
    run(&mut host, &mut engine, "dib");
    assert_eq!(texts(&host), "one\ntwo ()\nthree\nfour");
    host.go_to(2, 0);
    run(&mut host, &mut engine, "dib");
    assert_eq!(texts(&host), "one\n\nfour");
    let holds_callout = |host: &TestHost| {
        let roots = host.document().roots().iter();
        roots
            .filter_map(|id| host.document().node(*id))
            .any(|node| node.kind == NodeKind::Callout)
    };
    assert!(holds_callout(&host));
    run(&mut host, &mut engine, "dab");
    assert_eq!(texts(&host), "one\nfour");
    assert!(!holds_callout(&host));
    run(&mut host, &mut engine, "dib");
    assert_eq!(texts(&host), "one\nfour");
}

#[test]
fn line_commands_inside_a_cell_stay_inside_the_table() {
    let mut nodes = vec![paragraph("one")];
    nodes.extend(table(["aaa", "bbb", "ccc", "ddd"]));
    nodes.push(paragraph("two"));
    let mut host = TestHost::of(nodes);
    let mut engine = Engine::default();
    host.go_to(2, 0);
    let before = host.document().block_count();
    run(&mut host, &mut engine, "J");
    assert_eq!(
        host.document()
            .block_at(2)
            .unwrap()
            .text()
            .unwrap()
            .as_str(),
        "bbb"
    );
    run(&mut host, &mut engine, "dd");
    assert_eq!(host.document().block_count(), before);
    run(&mut host, &mut engine, "onew<Esc>Oup<Esc>");
    assert_eq!(host.document().block_count(), before + 2);
    let parent = |block: usize| host.document().block_at(block).unwrap().parent;
    assert_eq!((parent(3), parent(4)), (parent(2), parent(2)));
    assert_eq!(host.document().validate(), Ok(()));
}
