use crate::sample::{at, build, container, image, paragraph, texts};
use proptest::prelude::*;
use scribe_core::edit::{self, Outline, OutlineChange, Section, Side, heading_title};
use scribe_core::{
    Document, History, Id, Node, NodeKind, Operation, Selection, StyleRef, Transaction,
};

fn levels(style: StyleRef) -> u8 {
    style.heading_level()
}

fn outline_of(document: &Document) -> Outline {
    Outline::of(document, &levels)
}

pub fn assert_outline_followed(
    outline: &mut Outline,
    document: &Document,
    transaction: &Transaction,
) {
    let before = outline.clone();
    let change = outline.follow(document, transaction, &levels);
    assert_eq!(*outline, outline_of(document));
    assert_eq!(change == OutlineChange::Sections, *outline != before);
}

fn titles(document: &Document) -> Vec<String> {
    let outline = outline_of(document);
    let headings = outline.sections().iter();
    headings
        .map(|section| heading_title(document.node(section.heading).unwrap()))
        .collect()
}

pub fn assert_titles_followed(before: &Document, after: &Document, transaction: &Transaction) {
    let change = outline_of(before).follow(after, transaction, &levels);
    if titles(before) != titles(after) {
        assert_ne!(change, OutlineChange::Nothing);
    }
}

fn styled(name: char, level: u8) -> Node {
    let node = paragraph(&name.to_string());
    if level == 0 {
        node
    } else {
        node.styled(StyleRef::Heading(level))
    }
}

fn chapter(levels: &str) -> Document {
    let nodes = levels
        .bytes()
        .zip('a'..)
        .map(|(level, name)| styled(name, level - b'0'));
    build(nodes.collect()).unwrap()
}

fn order(document: &Document) -> String {
    texts(document).concat()
}

fn id_at(document: &Document, block: usize) -> Id {
    document.block_at(block).unwrap().id
}

fn move_of(document: &Document, heading: Id, side: Side) -> Transaction {
    let outline = outline_of(document);
    let selection = Selection::at(at(document, 0, 0));
    let transaction = edit::move_section(document, selection, &outline, heading, side);
    assert_ne!(transaction.is_empty(), outline.can_move(heading, side));
    assert_eq!(transaction.selection_after, Some(selection));
    transaction
}

fn moved(document: &Document, block: usize, side: Side) -> Document {
    let transaction = move_of(document, id_at(document, block), side);
    let result = document.apply(&transaction).unwrap();
    assert_eq!(result.validate(), Ok(()));
    result
}

#[test]
fn the_outline_lists_headings_with_the_text_that_belongs_to_them() {
    let document = chapter("0102010");
    let section = |block, level, end: Option<usize>| Section {
        heading: id_at(&document, block),
        level,
        ends_before: end.map(|block| id_at(&document, block)),
        is_movable: true,
    };
    let expected = [
        section(1, 1, Some(5)),
        section(3, 2, Some(5)),
        section(5, 1, None),
    ];
    assert_eq!(outline_of(&document).sections(), expected);
}

#[test]
fn a_section_ends_at_the_next_heading_that_is_not_below_it() {
    let document = chapter("2313210");
    let ends: Vec<Option<usize>> = outline_of(&document)
        .sections()
        .iter()
        .map(|section| {
            let end = section.ends_before?;
            document.block_index(end)
        })
        .collect();
    let expected = [Some(2), Some(2), Some(5), Some(4), Some(5), None];
    assert_eq!(ends, expected);
}

#[test]
fn the_levels_of_own_heading_styles_can_be_given() {
    let outline = Outline::of(&chapter("00"), &|_| 2);
    let levels: Vec<u8> = outline
        .sections()
        .iter()
        .map(|section| section.level)
        .collect();
    assert_eq!(levels, [2, 2]);
}

#[test]
fn sections_move_past_their_neighbours_with_everything_in_them() {
    use Side::{After, Before};
    let document = chapter("0102010");
    assert_eq!(order(&moved(&document, 1, After)), "afgbcde");
    assert_eq!(order(&moved(&document, 5, Before)), "afgbcde");
    assert_eq!(order(&moved(&document, 1, Before)), "abcdefg");
    assert_eq!(order(&moved(&document, 5, After)), "abcdefg");
    assert_eq!(order(&moved(&document, 0, After)), "abcdefg");
}

#[test]
fn sections_move_into_the_neighbouring_part_and_back() {
    use Side::{After, Before};
    let document = chapter("12201020");
    let next = moved(&document, 2, After);
    assert_eq!(order(&next), "abefcdgh");
    assert_eq!(order(&moved(&next, 4, Before)), "abcdefgh");
    assert_eq!(order(&moved(&document, 1, Before)), "abcdefgh");
    assert_eq!(order(&moved(&chapter("132"), 2, Before)), "acb");
    assert_eq!(order(&moved(&chapter("32"), 1, Before)), "ba");
    assert_eq!(order(&moved(&chapter("121"), 1, After)), "acb");
}

#[test]
fn the_shorter_side_moves() {
    let document = chapter("1000010");
    let first = move_of(&document, id_at(&document, 0), Side::After);
    let second = move_of(&document, id_at(&document, 5), Side::Before);
    assert_eq!(first.operations.len(), 2);
    assert_eq!(first.operations, second.operations);
    let is_move = |operation: &Operation| matches!(operation, Operation::MoveNode { .. });
    assert!(first.operations.iter().all(is_move));
}

fn boxed(heading: Node, kind: NodeKind) -> Vec<Node> {
    let holder = container(kind);
    vec![heading.inside(holder.id), holder]
}

#[test]
fn a_section_takes_its_table_along_and_leaves_a_paragraph_to_type_in() {
    let document = chapter("1010");
    let selection = Selection::at(at(&document, 1, 1));
    let document = document
        .apply(&edit::insert_table(&document, selection, 2, 2))
        .unwrap();
    let is_table = |id: &Id| document.node(*id).unwrap().kind == NodeKind::Table;
    let table = *document.roots().iter().find(|id| is_table(id)).unwrap();
    let last = document.block_count() - 2;
    let swapped = moved(&document, last, Side::Before);
    assert_eq!(swapped.node(table), document.node(table));
    let place = |document: &Document| document.index_in_parent(table).unwrap();
    assert!(place(&swapped) > place(&document));
    assert_eq!(swapped.last_block().unwrap().parent, None);
}

#[test]
fn a_table_that_comes_last_gets_a_paragraph_after_it() {
    let table = container(NodeKind::Table);
    let row = container(NodeKind::Row).inside(table.id);
    let cell = container(NodeKind::Cell).inside(row.id);
    let document = build(vec![
        styled('a', 1),
        styled('b', 0).inside(cell.id),
        table,
        row,
        cell,
        styled('c', 1),
    ])
    .unwrap();
    let swapped = moved(&document, 0, Side::After);
    assert_eq!(texts(&swapped), ["c", "a", "b", ""]);
    assert_eq!(swapped.last_block().unwrap().parent, None);
}

#[test]
fn headings_in_boxes_are_listed_but_do_not_move() {
    let mut nodes = vec![styled('a', 1), styled('b', 0)];
    nodes.extend(boxed(styled('c', 2), NodeKind::Callout));
    nodes.push(styled('d', 1));
    let document = build(nodes).unwrap();
    let outline = outline_of(&document);
    let [first, boxed, last] = outline.sections() else {
        panic!("{outline:?}");
    };
    assert!(!boxed.is_movable);
    assert_eq!(first.ends_before, Some(last.heading));
    assert_eq!(boxed.ends_before, Some(last.heading));
    assert!(!outline.can_move(boxed.heading, Side::Before));
    assert_eq!(order(&moved(&document, 0, Side::After)), "dabc");
}

#[test]
fn footnotes_are_no_part_of_a_section() {
    let notes = container(NodeKind::Notes);
    let note = container(NodeKind::Footnote).inside(notes.id);
    let nodes = vec![
        styled('a', 1),
        styled('b', 1),
        styled('c', 0),
        styled('n', 1).inside(note.id),
        notes,
        note,
    ];
    let document = build(nodes).unwrap();
    assert_eq!(outline_of(&document).sections().len(), 2);
    assert_eq!(order(&moved(&document, 0, Side::After)), "bcan");
}

#[test]
fn an_outline_of_another_version_moves_nothing_that_is_gone() {
    let document = chapter("101010");
    let outline = outline_of(&document);
    let gone = id_at(&document, 2);
    let selection = Selection::at(at(&document, 0, 0));
    let shorter = document
        .apply(&edit::remove_blocks(&document, selection, gone, gone))
        .unwrap();
    for heading in [gone, id_at(&document, 0)] {
        let transaction = edit::move_section(&shorter, selection, &outline, heading, Side::After);
        assert!(shorter.apply(&transaction).is_ok());
    }
}

#[test]
fn the_section_around_a_paragraph_is_that_of_the_heading_above() {
    let mut nodes = vec![styled('a', 0), styled('b', 1), styled('c', 0)];
    nodes.extend(boxed(styled('d', 2), NodeKind::Callout));
    nodes.extend([image(), styled('e', 1)]);
    let document = build(nodes).unwrap();
    let outline = outline_of(&document);
    let around: Vec<Option<usize>> = document
        .blocks()
        .map(|node| outline.index_around(&document, node.id))
        .collect();
    let expected = [None, Some(0), Some(0), Some(1), Some(1), Some(2)];
    assert_eq!(around, expected);
}

#[test]
fn typing_does_not_ask_for_the_styles_of_the_chapter() {
    let document = chapter("1000000000");
    let mut outline = outline_of(&document);
    let asked = std::cell::Cell::new(0);
    let counted = |style: StyleRef| {
        asked.set(asked.get() + 1);
        levels(style)
    };
    let caret = Selection::at(at(&document, 5, 1));
    for text in ["x", "\n"] {
        let typed = edit::insert_text(&document, caret, text);
        let changed = document.apply(&typed).unwrap();
        let change = outline.follow(&changed, &typed, &counted);
        assert_eq!(change, OutlineChange::Nothing);
    }
    assert!(asked.get() <= 4, "{}", asked.get());
}

#[test]
fn typing_in_a_heading_changes_only_titles() {
    let document = chapter("102");
    let mut outline = outline_of(&document);
    let expected = outline.clone();
    let typed = edit::insert_text(&document, Selection::at(at(&document, 2, 1)), "x");
    let changed = document.apply(&typed).unwrap();
    let back = Transaction::new(typed.inverted_operations().collect());
    for (document, transaction) in [(&changed, &typed), (&document, &back)] {
        let change = outline.follow(document, transaction, &levels);
        assert_eq!(change, OutlineChange::Titles);
        assert_eq!(outline, expected);
    }
}

#[test]
fn a_title_is_one_line_without_objects() {
    let title = |text: &str| heading_title(&paragraph(text));
    assert_eq!(title("  The\u{2028}old \t mill\u{FFFC} "), "The old mill");
    assert_eq!(title(" \u{FFFC}"), "");
    assert_eq!(heading_title(&image()), "");
}

#[test]
fn a_heading_that_changes_with_its_box_is_followed() {
    let document = build(
        [
            boxed(styled('a', 2), NodeKind::Callout),
            vec![styled('b', 1), styled('c', 0)],
        ]
        .concat(),
    )
    .unwrap();
    let callout = document.roots()[0];
    let mut outline = outline_of(&document);
    let move_box = Transaction::new(vec![Operation::MoveNode {
        node: callout,
        from_parent: None,
        from_after: None,
        to_parent: None,
        to_after: Some(id_at(&document, 1)),
    }]);
    let changed = document.apply(&move_box).unwrap();
    assert_outline_followed(&mut outline, &changed, &move_box);
    assert_eq!(outline.sections()[1].heading, id_at(&document, 0));
}

fn length_of_section(document: &Document, heading: Id) -> usize {
    let outline = outline_of(document);
    let found = outline
        .sections()
        .iter()
        .find(|section| section.heading == heading);
    let index = |id| document.block_index(id).unwrap();
    found.map_or(0, |section| {
        let end = section.ends_before.map_or(document.block_count(), index);
        end - index(heading)
    })
}

fn is_below_a_higher_heading(document: &Document, heading: Id) -> bool {
    let outline = outline_of(document);
    let sections = outline.sections();
    let index = sections
        .iter()
        .position(|section| section.heading == heading);
    index.is_some_and(|index| {
        let level = sections[index].level;
        sections[..index]
            .iter()
            .any(|earlier| earlier.level < level)
    })
}

fn sorted(text: &str) -> Vec<char> {
    let mut letters: Vec<char> = text.chars().collect();
    letters.sort_unstable();
    letters
}

proptest! {
    #[test]
    fn any_moves_keep_every_paragraph_and_undo_gives_the_original(
        levels in proptest::collection::vec(0..4_u8, 20),
        steps in proptest::collection::vec((any::<proptest::sample::Index>(), any::<bool>()), 30),
    ) {
        let levels: String = levels.iter().map(u8::to_string).collect();
        let original = chapter(&levels);
        let mut history = History::new(original.clone(), Id::generate(), Id::generate());
        let mut outline = outline_of(&original);
        for (block, is_before) in steps {
            let before = history.document().clone();
            let heading = id_at(&before, block.index(before.block_count()));
            let (side, back) = if is_before {
                (Side::Before, Side::After)
            } else {
                (Side::After, Side::Before)
            };
            let Some(entry) = history.commit(move_of(&before, heading, side)).unwrap() else {
                continue;
            };
            let after = history.document();
            assert_outline_followed(&mut outline, after, &entry.transaction);
            prop_assert_eq!(sorted(&order(after)), sorted(&order(&original)));
            let kept_content =
                length_of_section(&before, heading) == length_of_section(after, heading);
            if kept_content && (is_before || is_below_a_higher_heading(&before, heading)) {
                let returned = after.apply(&move_of(after, heading, back)).unwrap();
                prop_assert_eq!(&returned, &before);
            }
        }
        while let Some(entry) = history.undo(0).unwrap() {
            assert_outline_followed(&mut outline, history.document(), &entry.transaction);
        }
        prop_assert_eq!(history.document(), &original);
    }
}
