#![allow(clippy::unwrap_used)]

use gpui::{Entity, Focusable, TestAppContext, VisualTestContext, px, size};
use scribe_app::editor::{EditorView, Page};
use scribe_app::keys::Keyboard;
use scribe_app::start::prepare;
use scribe_core::edit::insert_footnote;
use scribe_core::{
    BlockPicture, Document, DocumentParts, Id, MarkRun, Marks, Node, Picture, Position, Selection,
    StyleRef, Text, TextPicture,
};
use scribe_text::Typesetter;
use serde_json::Value;

struct Desk {
    _keyboard: Entity<Keyboard<EditorView>>,
    cx: VisualTestContext,
}

impl Desk {
    fn new(cx: &mut TestAppContext) -> Self {
        let nodes = vec![
            Node::paragraph(Text::plain("Salt")).styled(StyleRef::Title),
            Node::paragraph(Text::plain("The river ran.")),
            Node::paragraph(Text::plain("Ice")).styled(StyleRef::Heading(2)),
        ];
        Self::of_nodes(nodes, cx)
    }

    fn of_nodes(nodes: Vec<Node>, cx: &mut TestAppContext) -> Self {
        let parts = DocumentParts::in_order(Id::generate(), nodes);
        Self::showing(Document::from_parts(parts).unwrap(), cx)
    }

    fn showing(document: Document, cx: &mut TestAppContext) -> Self {
        cx.update(prepare).unwrap();
        let page = Page::new(document, Typesetter::with_bundled_fonts());
        let window = cx.open_window(size(px(800.0), px(600.0)), |window, cx| {
            EditorView::new(page, window, cx)
        });
        let view = window.root(cx).unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        let keyboard = cx.update(|window, cx| {
            window.activate_window();
            let focus = view.focus_handle(cx);
            window.focus(&focus, cx);
            Keyboard::listen(&view, window, cx)
        });
        cx.simulate_accessibility_activation();
        Self {
            _keyboard: keyboard,
            cx,
        }
    }

    fn tree(&mut self) -> Value {
        self.cx.run_until_parked();
        let json = self.cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            window.debug_a11y_tree_json()
        });
        serde_json::from_str(&json.unwrap()).unwrap()
    }
}

fn child(tree: &Value, parent: &Value, index: usize) -> Value {
    let id = parent["children"][index].as_str().unwrap();
    tree["nodes"][id].clone()
}

#[gpui::test]
fn the_document_is_published_with_headings_and_text(cx: &mut TestAppContext) {
    let tree = Desk::new(cx).tree();
    let focus = tree["gpui_focus"].as_str().unwrap();
    let document = tree["nodes"][focus].clone();
    assert_eq!(document["aria"]["role"], "MultilineTextInput");
    assert_eq!(document["aria"]["label"], "Document");
    let actions = document["aria"]["on_action"].as_array().unwrap();
    for action in ["SetTextSelection", "ReplaceSelectedText"] {
        assert!(actions.iter().any(|known| known == action), "{actions:?}");
    }
    let expected = [
        ("Heading", "label", "Salt", Some(1)),
        ("TextRun", "value", "Salt\n", None),
        ("TextRun", "value", "The river ran.\n", None),
        ("Heading", "label", "Ice", Some(2)),
        ("TextRun", "value", "Ice", None),
    ];
    assert_eq!(
        document["children"].as_array().unwrap().len(),
        expected.len()
    );
    for (index, (role, property, text, level)) in expected.into_iter().enumerate() {
        let node = child(&tree, &document, index)["aria"].clone();
        assert_eq!(
            (&node["role"], &node[property]),
            (&role.into(), &text.into())
        );
        assert_eq!(node["level"].as_u64(), level);
    }
}

#[gpui::test]
fn typed_text_is_published(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.cx.simulate_keystrokes("end s");
    let tree = desk.tree();
    let focus = tree["gpui_focus"].as_str().unwrap();
    let title = child(&tree, &tree["nodes"][focus], 1);
    assert_eq!(title["aria"]["value"], "Salts\n");
}

#[gpui::test]
fn pictures_are_read_by_their_descriptions(cx: &mut TestAppContext) {
    let described = |description: &str| Picture {
        asset: "c".repeat(64),
        pixel_width: 40,
        pixel_height: 20,
        description: description.to_owned(),
    };
    let object = TextPicture::new(described("a sword")).to_object();
    let marks = Marks {
        object: Some(object.into()),
        ..Marks::default()
    };
    let runs = [(5, Marks::default()), (1, marks), (4, Marks::default())];
    let runs = runs.map(|(length, marks)| MarkRun { length, marks });
    let text = Text::from_runs("take \u{fffc} now", runs.to_vec()).unwrap();
    let nodes = vec![
        Node::paragraph(text),
        BlockPicture::new(described("The old mill")).to_node(),
        Node::horizontal_line(),
        Node::paragraph(Text::plain("end")),
    ];
    let tree = Desk::of_nodes(nodes, cx).tree();
    let focus = tree["gpui_focus"].as_str().unwrap();
    let document = tree["nodes"][focus].clone();
    let read = document["children"].as_array().unwrap().len();
    let read: Vec<String> = (0..read)
        .map(|index| {
            child(&tree, &document, index)["aria"]["value"]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect();
    assert_eq!(
        read.concat(),
        "take a sword now\nThe old mill\nHorizontal line\nend"
    );
}

#[gpui::test]
fn footnote_marks_are_read_with_their_number(cx: &mut TestAppContext) {
    let text = Node::paragraph(Text::plain("take now"));
    let place = Selection::at(Position::new(text.id, 4));
    let parts = DocumentParts::in_order(Id::generate(), vec![text]);
    let document = Document::from_parts(parts).unwrap();
    let noted = insert_footnote(&document, place, &Marks::default());
    let mut desk = Desk::showing(document.apply(&noted).unwrap(), cx);
    let tree = desk.tree();
    let focus = tree["gpui_focus"].as_str().unwrap();
    let document = tree["nodes"][focus].clone();
    let line = child(&tree, &document, 0);
    assert_eq!(line["aria"]["value"].as_str(), Some("takefootnote 1 now\n"));
}
