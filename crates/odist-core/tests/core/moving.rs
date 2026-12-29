use crate::sample::{at, between, build, container, document_of, image, paragraph, texts};
use odist_core::edit::{self, Side};
use odist_core::{Document, NodeKind, Selection};

fn moved(document: &Document, selection: Selection, side: Side) -> String {
    let transaction = edit::move_paragraphs(document, selection, side);
    assert_eq!(transaction.selection_after, Some(selection));
    let after = document.apply(&transaction).unwrap();
    assert_eq!(after.validate(), Ok(()));
    texts(&after).join("|")
}

#[test]
fn a_paragraph_changes_places_with_the_one_beside_it() {
    let document = document_of(&["a", "b", "c"]);
    let caret = Selection::at(at(&document, 1, 1));
    assert_eq!(moved(&document, caret, Side::Before), "b|a|c");
    assert_eq!(moved(&document, caret, Side::After), "a|c|b");
    let first = Selection::at(at(&document, 0, 0));
    assert_eq!(moved(&document, first, Side::Before), "a|b|c");
    let last = Selection::at(at(&document, 2, 0));
    assert_eq!(moved(&document, last, Side::After), "a|b|c");
}

#[test]
fn selected_paragraphs_move_together_in_either_direction() {
    let document = document_of(&["a", "b", "c", "d"]);
    let selections = [
        between(&document, (1, 0), (2, 1)),
        between(&document, (2, 1), (1, 0)),
    ];
    for selection in selections {
        assert_eq!(moved(&document, selection, Side::Before), "b|c|a|d");
        assert_eq!(moved(&document, selection, Side::After), "a|d|b|c");
    }
}

#[test]
fn a_paragraph_passes_a_box_as_a_whole_and_stays_inside_its_own() {
    let filled = container(NodeKind::Callout);
    let inner = ["x", "y"].map(|text| paragraph(text).inside(filled.id));
    let mut nodes = vec![paragraph("a")];
    nodes.extend(inner);
    nodes.extend([filled, paragraph("b")]);
    let document = build(nodes).unwrap();
    let caret = |index| Selection::at(at(&document, index, 0));
    let index_of = |text: &str| {
        let mut blocks = document.blocks();
        blocks
            .position(|node| node.text().is_some_and(|known| known.as_str() == text))
            .unwrap()
    };
    let [a, x, y, b] = ["a", "x", "y", "b"].map(index_of);
    assert_eq!(moved(&document, caret(a), Side::After), "x|y|a|b");
    assert_eq!(moved(&document, caret(b), Side::Before), "a|b|x|y");
    assert_eq!(moved(&document, caret(y), Side::Before), "a|y|x|b");
    assert_eq!(moved(&document, caret(x), Side::Before), "a|x|y|b");
    let across = between(&document, (y, 0), (b, 1));
    assert_eq!(moved(&document, across, Side::Before), "x|y|b|a");
}

#[test]
fn an_image_can_be_moved_and_be_passed() {
    let document = build(vec![paragraph("a"), image(), paragraph("b")]).unwrap();
    let caret = Selection::at(at(&document, 0, 0));
    let transaction = edit::move_paragraphs(&document, caret, Side::After);
    let after = document.apply(&transaction).unwrap();
    let kinds: Vec<_> = after.blocks().map(|node| node.kind.clone()).collect();
    assert_eq!(kinds.first(), Some(&NodeKind::Image));
    assert_eq!(texts(&after), ["", "a", "b"]);
}
