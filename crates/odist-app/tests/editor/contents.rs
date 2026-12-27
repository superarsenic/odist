use crate::desk::Desk;
use gpui::{Modifiers, TestAppContext, point, px};
use odist_core::{Node, NodeKind, StyleRef, Text};

impl Desk {
    fn contents(&mut self) -> Vec<usize> {
        self.page(|page| {
            let blocks = page.document().blocks().enumerate();
            let contents = blocks.filter(|(_, node)| node.kind == NodeKind::Contents);
            contents.map(|(index, _)| index).collect()
        })
    }
}

fn chapter() -> Vec<Node> {
    let heading = |text| Node::paragraph(Text::plain(text)).styled(StyleRef::Heading(1));
    vec![
        Node::paragraph(Text::plain("before")),
        heading("One"),
        heading("Two"),
    ]
}

#[gpui::test]
fn contents_are_inserted_cut_pasted_and_undone(cx: &mut TestAppContext) {
    let mut desk = Desk::of_nodes(chapter(), cx);
    desk.put_caret(0, 6);
    desk.run("editor.contents.insert");
    assert_eq!(desk.contents(), [1]);
    desk.put_caret(1, 0);
    desk.run("editor.cut");
    assert!(desk.contents().is_empty());
    desk.put_caret(0, 6);
    desk.press("ctrl-v");
    desk.cx.run_until_parked();
    assert_eq!(desk.contents().len(), 1);
    desk.run("editor.undo");
    desk.run("editor.undo");
    assert_eq!(desk.contents(), [1]);
}

#[gpui::test]
fn the_caret_passes_contents_and_writing_there_leaves_them_alone(cx: &mut TestAppContext) {
    let mut desk = Desk::of_nodes(chapter(), cx);
    desk.put_caret(0, 6);
    desk.run("editor.contents.insert");
    desk.put_caret(0, 6);
    for (key, expected) in [
        ("right", 1),
        ("right", 2),
        ("left", 1),
        ("up", 0),
        ("down", 1),
    ] {
        desk.press(key);
        assert_eq!(desk.caret().0, expected, "{key}");
    }
    desk.write("x");
    assert_eq!(desk.contents().len(), 1);
    assert!(desk.text().contains('x'));
}

#[gpui::test]
fn a_click_on_the_contents_puts_the_caret_on_the_block(cx: &mut TestAppContext) {
    let mut desk = Desk::of_nodes(chapter(), cx);
    desk.put_caret(0, 6);
    desk.run("editor.contents.insert");
    desk.put_caret(1, 0);
    let place = desk.bounds(0..0).origin + point(px(20.0), px(30.0));
    desk.put_caret(0, 0);
    desk.cx.simulate_click(place, Modifiers::default());
    assert_eq!(desk.caret(), (1, 0));
}
