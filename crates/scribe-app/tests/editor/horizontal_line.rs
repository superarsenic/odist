use crate::desk::Desk;
use gpui::{TestAppContext, point, px};
use scribe_core::{Node, NodeKind, Text};

impl Desk {
    fn lines(&mut self) -> Vec<bool> {
        self.page(|page| {
            let blocks = page.document().blocks();
            blocks
                .map(|node| node.kind == NodeKind::HorizontalLine)
                .collect()
        })
    }
}

fn with_a_line(cx: &mut TestAppContext) -> Desk {
    let nodes = vec![
        Node::paragraph(Text::plain("one")),
        Node::horizontal_line(),
        Node::paragraph(Text::plain("two")),
    ];
    Desk::of_nodes(nodes, cx)
}

#[gpui::test]
fn the_command_adds_a_line_and_one_undo_takes_it_back(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["one"], cx);
    desk.put_caret(0, 3);
    desk.run("editor.horizontalLine.insert");
    assert_eq!(desk.lines(), [false, true, false]);
    assert_eq!(desk.caret(), (2, 0));
    desk.run("editor.undo");
    assert_eq!(desk.lines(), [false]);
}

#[gpui::test]
fn hyphens_and_enter_draw_a_line_and_undo_brings_them_back(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&[""], cx);
    desk.write("---");
    desk.press("enter");
    assert_eq!(desk.lines(), [true, false]);
    desk.write("next");
    assert_eq!(desk.node(1).text().unwrap().as_str(), "next");
    desk.run("editor.undo");
    desk.run("editor.undo");
    assert_eq!(desk.lines(), [false]);
    assert_eq!(desk.node(0).text().unwrap().as_str(), "---");
    assert_eq!(desk.caret(), (0, 3));
}

#[gpui::test]
fn the_arrow_keys_and_the_mouse_reach_a_line(cx: &mut TestAppContext) {
    let mut desk = with_a_line(cx);
    desk.put_caret(0, 3);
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
    desk.put_caret(1, 0);
    let place = desk.bounds(0..0).origin + point(px(60.0), px(6.0));
    desk.put_caret(0, 0);
    desk.cx.simulate_click(place, gpui::Modifiers::default());
    assert_eq!(desk.caret(), (1, 0));
    desk.press("delete");
    assert_eq!(desk.lines(), [false, false, false]);
}

#[gpui::test]
fn a_line_alone_can_be_cut_and_pasted(cx: &mut TestAppContext) {
    let mut desk = with_a_line(cx);
    desk.put_caret(1, 0);
    desk.run("editor.cut");
    assert_eq!(desk.lines(), [false, false, false]);
    desk.put_caret(0, 3);
    desk.press("ctrl-v");
    desk.cx.run_until_parked();
    assert_eq!(desk.lines().iter().filter(|is_line| **is_line).count(), 1);
}
