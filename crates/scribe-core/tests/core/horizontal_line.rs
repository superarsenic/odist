use crate::page::Page;
use crate::sample::{build, paragraph};
use scribe_core::edit::{self, is_followed_by_body};
use scribe_core::{
    Alignment, Content, Document, ListItem, ListKind, Node, NodeKind, ParagraphBreak, Selection,
    StyleRef, Transaction, attribute,
};

fn shape(page: &Page) -> String {
    let shown = |node: &Node| match node.text() {
        Some(text) => format!("({})", text.as_str()),
        None => "-".to_owned(),
    };
    page.document.blocks().map(|node| shown(node)).collect()
}

fn line(selection: Selection) -> impl Fn(&Document) -> Transaction {
    move |document| edit::insert_horizontal_line(document, selection, &is_followed_by_body)
}

fn enter(selection: Selection) -> impl Fn(&Document) -> Transaction {
    move |document| edit::break_paragraph(document, selection, &is_followed_by_body)
}

fn page(nodes: Vec<Node>) -> Page {
    build(nodes).unwrap().into()
}

fn with(node: Node, name: &str, value: serde_json::Value) -> Node {
    Node {
        attributes: node.attributes.with(name, Some(value)),
        ..node
    }
}

#[test]
fn a_line_has_no_content_and_a_name_of_its_own() {
    assert_eq!(
        NodeKind::from_name("horizontalLine"),
        NodeKind::HorizontalLine
    );
    assert!(build(vec![Node::horizontal_line()]).is_ok());
    let text = paragraph("text").content;
    let written = Node::new(NodeKind::HorizontalLine, text);
    assert!(build(vec![written]).is_err());
    let holder = Node::new(NodeKind::HorizontalLine, Content::Children([].into()));
    assert!(build(vec![holder]).is_err());
}

#[test]
fn a_line_is_put_where_the_caret_is() {
    let cases = [
        (0, "-(one)(two)", (1, 0)),
        (1, "(o)-(ne)(two)", (2, 0)),
        (3, "(one)-(two)", (2, 0)),
    ];
    for (offset, expected, caret) in cases {
        let mut page = Page::of(&["one", "two"]);
        let after = page.change(line(page.caret(0, offset)));
        assert_eq!(shape(&page), expected);
        assert_eq!(after, page.caret(caret.0, caret.1));
    }
    let mut last = Page::of(&["one"]);
    let after = last.change(line(last.caret(0, 3)));
    assert_eq!(shape(&last), "(one)-()");
    assert_eq!(after, last.caret(2, 0));
    let mut selected = Page::of(&["one", "two"]);
    selected.change(line(selected.between((0, 1), (1, 1))));
    assert_eq!(shape(&selected), "(o)-(wo)");
}

#[test]
fn three_hyphens_or_underscores_and_enter_draw_a_line() {
    for typed in ["---", "___", "------"] {
        let mut page = Page::of(&["one", typed, "two"]);
        let end = page.block(1).text_length();
        let after = page.change(enter(page.caret(1, end)));
        assert_eq!(shape(&page), "(one)-()(two)", "{typed}");
        assert_eq!(after, page.caret(2, 0));
    }
}

#[test]
fn other_text_is_not_turned_into_a_line() {
    for typed in ["--", "***", "-_-", "--- ", "a---", "———"] {
        let mut page = Page::of(&[typed]);
        page.change(enter(page.caret(0, page.block(0).text_length())));
        assert_eq!(shape(&page), format!("({typed})()"));
    }
    let mut inside = Page::of(&["---"]);
    inside.change(enter(inside.caret(0, 2)));
    assert_eq!(shape(&inside), "(--)(-)");
    let item = ListItem::new(ListKind::Bullet, 0).to_attribute();
    let listed = with(paragraph("---"), attribute::LIST, item);
    let heading = paragraph("---").styled(StyleRef::Heading(1));
    for node in [listed, heading] {
        let mut page = page(vec![node]);
        page.change(enter(page.caret(0, 3)));
        assert_eq!(shape(&page), "(---)()");
    }
}

#[test]
fn a_typed_line_keeps_its_place_and_its_page_break() {
    let page_break = ParagraphBreak::Page.name().into();
    let quoted = paragraph("---").styled(StyleRef::Quote);
    let mut page = page(vec![
        paragraph("one"),
        with(quoted, attribute::BREAK, page_break),
    ]);
    page.change(enter(page.caret(1, 3)));
    let line = page.block(1);
    assert_eq!(line.kind, NodeKind::HorizontalLine);
    assert_eq!(line.style, StyleRef::Quote);
    assert_eq!(line.own_break(), Some(ParagraphBreak::Page));
    assert_eq!(page.block(2).own_break(), None);
}

#[test]
fn a_line_is_deleted_from_both_sides_and_from_itself() {
    let cases = [
        ((2, 0), false, "(one)(two)", (1, 0)),
        ((0, 3), true, "(one)(two)", (0, 3)),
        ((1, 0), false, "(one)()(two)", (1, 0)),
        ((1, 0), true, "(one)()(two)", (1, 0)),
    ];
    for (from, forward, expected, caret) in cases {
        let mut page = page(vec![
            paragraph("one"),
            Node::horizontal_line().styled(StyleRef::Quote),
            paragraph("two"),
        ]);
        let before = page.caret(from.0, from.1);
        let after = page.change(|document| {
            if forward {
                edit::delete_forward(document, before, 1)
            } else {
                edit::delete_backward(document, before, 1)
            }
        });
        assert_eq!(shape(&page), expected);
        assert_eq!(after, page.caret(caret.0, caret.1));
    }
}

#[test]
fn writing_on_a_line_starts_a_paragraph_after_it() {
    let mut page = page(vec![Node::horizontal_line()]);
    let caret = page.caret(0, 0);
    assert_eq!(
        edit::horizontal_line_at(&page.document, caret),
        Some(page.block(0).id)
    );
    page.change(|document| edit::insert_text(document, caret, "text"));
    assert_eq!(shape(&page), "-(text)");
    page.change(|document| edit::set_alignment(document, caret, Alignment::Center));
    assert_eq!(shape(&page), "-(text)");
}

#[test]
fn a_line_is_copied_and_pasted() {
    let mut page = page(vec![
        paragraph("one"),
        Node::horizontal_line(),
        paragraph(""),
    ]);
    let copied = edit::copy_fragment(&page.document, page.caret(1, 0));
    let caret = page.caret(2, 0);
    page.change(|document| edit::paste_fragment(document, caret, &copied));
    assert!(shape(&page).starts_with("(one)--"));
    assert_ne!(page.block(1).id, page.block(2).id);
}
