#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used)]

mod support;

use odist_core::edit::{self, Side, is_followed_by_body};
use odist_core::{
    Alignment, CharOffset, Content, Document, History, Id, ListKind, LogEntry, Look, Marks, Node,
    NodeKind, Operation, PageSetup, Position, Selection, StyleRef, Text, Transaction, attribute,
};
use odist_layout::{Changes, DocumentLayout, LineNumbers, NotePlace, Sheet};
use odist_scene::{GlyphRun, Layer, Point, Rectangle};
use proptest::prelude::*;
use std::sync::Arc;
use support::tables::{LETTERS, NewCell, apply, cells, table_nodes};
use support::*;

#[derive(Clone, Copy, Debug)]
enum Step {
    Type(u32, u32, usize),
    Backspace(u32, u32),
    Enter(u32, u32),
    Select(u32, u32, u32, u32, u8),
    RemoveBlocks(u32, u32),
    InsertBox(u32),
    MoveIntoBox(u32),
    ChangeBox(usize, usize),
    InsertTable(u32, u8),
    EditTable(u32, u32, u8),
    ChangeTable(u32, usize, usize),
    Undo(u8),
    Redo,
    Scroll(i32),
    Resize(u16),
    Pages(u8, bool),
    Columns(u32, u32, u8),
    Break(u32, usize),
    KeepWithNext(u32, bool),
    List(u32, u32, u8),
    Picture(u32, usize, u8),
    Caption(u32, bool),
    Footnote(u32, u32, u8),
    Background,
}

const PICTURES: [(u32, u32); 4] = [(400, 200), (1_500, 300), (300, 3_000), (20, 10)];
const HALF_OF_A_HIGH_LINE: f32 = 100.0;
const LINES_FROM: u8 = 113;
const CUSTOM_BLOCKS_FROM: u8 = 110;
const BREAKS: [Option<&str>; 4] = [None, Some("page"), Some("section"), Some("page-section")];
const BOX_CHANGES: [(&str, [&str; 3]); 3] = [
    (attribute::CALLOUT_KIND, ["note", "sidebar", "tip"]),
    (
        attribute::CALLOUT_TITLE,
        [
            "Aside",
            "a longer label of several words that wraps in a narrow place",
            "",
        ],
    ),
    (attribute::CALLOUT_COLOR, ["red", "blue", ""]),
];
#[derive(Clone, Copy, Debug)]
enum TablePartKind {
    Table,
    Row,
    Cell,
}

const TABLE_CHANGES: [(TablePartKind, &str, [&str; 3]); 14] = [
    (
        TablePartKind::Table,
        attribute::COLUMN_WIDTHS,
        ["1500,1000,3000", "4000,500", ""],
    ),
    (
        TablePartKind::Table,
        attribute::TABLE_ALIGNMENT,
        ["center", "end", "start"],
    ),
    (
        TablePartKind::Table,
        attribute::TABLE_BORDERS,
        ["none", "outer", ""],
    ),
    (
        TablePartKind::Table,
        attribute::SHOWN_PARTS,
        ["total", "first rows", ""],
    ),
    (
        TablePartKind::Row,
        attribute::ROW_BREAKS,
        ["true", "true", ""],
    ),
    (TablePartKind::Row, attribute::HEADER, ["true", "true", ""]),
    (TablePartKind::Row, attribute::ROW_HEIGHT, ["90", "20", ""]),
    (
        TablePartKind::Cell,
        attribute::TEXT_DIRECTION,
        ["up", "down", ""],
    ),
    (TablePartKind::Cell, attribute::COLUMN_SPAN, ["2", "3", "1"]),
    (TablePartKind::Cell, attribute::ROW_SPAN, ["2", "3", "1"]),
    (
        TablePartKind::Cell,
        attribute::PADDING,
        ["15 6 30 24", "0 0 0 0", ""],
    ),
    (
        TablePartKind::Cell,
        attribute::VERTICAL_ALIGNMENT,
        ["middle", "bottom", "top"],
    ),
    (
        TablePartKind::Cell,
        attribute::SHADING,
        ["#101040", "red", ""],
    ),
    (
        TablePartKind::Cell,
        "border-left",
        ["dashed 1.50 #0000ff", "none", ""],
    ),
];
const INSIDE_THE_TEXT: f32 = 0.5;
const TYPED: [&str; 4] = ["x", "some more words ", "two\nlines", "שלום עולם "];

fn steps() -> impl Strategy<Value = Vec<Step>> {
    let place = || (any::<u32>(), any::<u32>());
    let step = prop_oneof![
        4 => (place(), 0..TYPED.len()).prop_map(|((a, b), text)| Step::Type(a, b, text)),
        3 => place().prop_map(|(a, b)| Step::Backspace(a, b)),
        3 => place().prop_map(|(a, b)| Step::Enter(a, b)),
        4 => (place(), place(), 0u8..6)
            .prop_map(|((a, b), (c, d), what)| Step::Select(a, b, c, d, what)),
        1 => place().prop_map(|(a, b)| Step::RemoveBlocks(a, b)),
        2 => any::<u32>().prop_map(Step::InsertBox),
        2 => any::<u32>().prop_map(Step::MoveIntoBox),
        2 => (0..BOX_CHANGES.len(), 0usize..3).prop_map(|(name, value)| Step::ChangeBox(name, value)),
        2 => (any::<u32>(), any::<u8>()).prop_map(|(a, shape)| Step::InsertTable(a, shape)),
        6 => (place(), 0u8..13).prop_map(|((a, b), what)| Step::EditTable(a, b, what)),
        5 => (any::<u32>(), 0..TABLE_CHANGES.len(), 0usize..3)
            .prop_map(|(a, name, value)| Step::ChangeTable(a, name, value)),
        3 => (1u8..4).prop_map(Step::Undo),
        1 => Just(Step::Redo),
        3 => (-900i32..900).prop_map(Step::Scroll),
        1 => (150u16..700).prop_map(Step::Resize),
        2 => (0u8..5, any::<bool>()).prop_map(|(columns, turned)| Step::Pages(columns, turned)),
        3 => (place(), 0u8..4).prop_map(|((a, b), columns)| Step::Columns(a, b, columns)),
        2 => (any::<u32>(), 0..BREAKS.len()).prop_map(|(a, kind)| Step::Break(a, kind)),
        2 => (any::<u32>(), any::<bool>()).prop_map(|(a, keeps)| Step::KeepWithNext(a, keeps)),
        8 => (any::<u32>(), any::<u32>(), 0u8..8)
            .prop_map(|(a, count, what)| Step::List(a, count, what)),
        3 => (any::<u32>(), 0..PICTURES.len(), any::<u8>())
            .prop_map(|(a, size, width)| Step::Picture(a, size, width)),
        3 => (any::<u32>(), any::<bool>()).prop_map(|(a, long)| Step::Caption(a, long)),
        6 => (place(), any::<u8>()).prop_map(|((a, b), words)| Step::Footnote(a, b, words)),
        2 => Just(Step::Background),
    ];
    proptest::collection::vec(step, 1..40)
}

fn place(document: &Document, block: u32, offset: u32) -> Position {
    let index = block as usize % document.block_count();
    let node = document.block_at(index).unwrap();
    Position::new(node.id, offset % (node.text_length() + 1))
}

fn first_box(document: &Document) -> Option<Id> {
    document.blocks().find_map(|node| {
        document
            .ancestors(node.id)
            .find(|node| node.kind == NodeKind::Callout)
            .map(|node| node.id)
    })
}

fn chapter_with_a_table() -> Document {
    let mut nodes: Vec<Node> = chapter(1_200)
        .blocks()
        .map(|node| node.as_ref().clone())
        .collect();
    let mut rows = cells(&LETTERS);
    rows[0][0].attributes = vec![(attribute::ROW_SPAN, "2")];
    rows[1].remove(0);
    nodes.splice(2..2, table_nodes(None, rows));
    document_of(nodes)
}

fn cell_places(document: &Document) -> Vec<Position> {
    let is_in_table = |node: &&Node| document.table_at(node.id).is_some();
    let places = document.blocks().map(AsRef::as_ref).filter(is_in_table);
    places.map(|node| Position::new(node.id, 0)).collect()
}

fn cell_place(document: &Document, which: u32) -> Option<Position> {
    let places = cell_places(document);
    let index = (which as usize).checked_rem(places.len())?;
    Some(places[index])
}

fn inserted_table(document: &Document, block: u32, shape: u8) -> Transaction {
    let beside = document.node(place(document, block, 0).node).unwrap();
    let (rows, columns) = (usize::from(shape % 4) + 1, usize::from(shape / 4 % 3) + 1);
    let holds_table = document.table_at(beside.id).is_some();
    let parent = beside.parent.filter(|_| shape >= 128 || !holds_table);
    let after = if parent == beside.parent {
        beside.id
    } else {
        document.path(beside.id)[0]
    };
    let texts = (0..rows)
        .map(|row| {
            let words = |column| ["one", "several words to wrap "][(row + column) % 2];
            (0..columns)
                .map(|column| words(column).repeat(row + 1).as_str().into())
                .collect()
        })
        .collect();
    let mut last_in = std::collections::HashMap::new();
    let operations = table_nodes(parent, texts).into_iter().enumerate();
    let operations = operations.map(|(index, node)| {
        let former = last_in.insert(node.parent, node.id);
        Operation::InsertNode {
            after: if index == 0 { Some(after) } else { former },
            node: Arc::new(node),
        }
    });
    Transaction::new(operations.collect())
}

fn edited_table(document: &Document, which: u32, other: u32, what: u8) -> Option<Transaction> {
    let selection = Selection {
        anchor: cell_place(document, which)?,
        caret: cell_place(document, other)?,
    };
    let caret = Selection::at(selection.caret);
    Some(match what {
        0 => edit::insert_table_row(document, caret, Side::After),
        1 => edit::insert_table_rows(document, selection, Side::Before),
        2 => edit::insert_table_column(document, caret, Side::After),
        3 => edit::insert_table_columns(document, selection, Side::Before),
        4 => edit::delete_table_rows(document, caret),
        5 => edit::delete_table_columns(document, caret),
        6 => edit::delete_table(document, caret),
        7 => edit::insert_text(document, caret, &"a long story ".repeat(150)),
        8 => edit::insert_text(document, caret, "\u{2028}"),
        9 => edit::delete_backward(document, caret, 1),
        _ => edit::insert_text(document, caret, "words that wrap in a narrow cell "),
    })
}

fn changed_table(
    document: &Document,
    which: u32,
    name: usize,
    value: usize,
) -> Option<Transaction> {
    let (kind, name, values) = TABLE_CHANGES[name];
    let block = cell_place(document, which)?.node;
    let table = document.table_at(block)?;
    let cell = document.cell_holding(&table, block)?.id;
    let node = match kind {
        TablePartKind::Table => table.id(),
        TablePartKind::Row => document.node(cell)?.parent?,
        TablePartKind::Cell => cell,
    };
    let to = Some(values[value]).filter(|value| !value.is_empty());
    Some(Transaction::new(vec![Operation::SetAttribute {
        node,
        name: name.into(),
        from: document.node(node)?.attributes.get(name).cloned(),
        to: to.map(Into::into),
    }]))
}

fn moved_into_box(document: &Document, block: u32) -> Option<Transaction> {
    let target = first_box(document)?;
    let node = document.node(place(document, block, 0).node)?;
    let siblings = document.siblings(node.parent);
    if node.parent == Some(target) || siblings.len() < 2 || document.is_within(target, node.id) {
        return None;
    }
    let from = document.place_of(node.id)?;
    Some(Transaction::new(vec![Operation::MoveNode {
        node: node.id,
        from_parent: from.parent,
        from_after: from.after,
        to_parent: Some(target),
        to_after: None,
    }]))
}

fn transaction_of(document: &Document, step: Step) -> Option<Transaction> {
    let at = |block, offset| Selection::at(place(document, block, offset));
    Some(match step {
        Step::Type(block, offset, text) => {
            edit::insert_text(document, at(block, offset), TYPED[text])
        }
        Step::Backspace(block, offset) => edit::delete_backward(document, at(block, offset), 1),
        Step::Enter(block, offset) => {
            edit::break_paragraph(document, at(block, offset), &is_followed_by_body)
        }
        Step::Select(block, offset, other, end, what) => {
            let selection = Selection {
                anchor: place(document, block, offset),
                caret: place(document, other, end),
            };
            match what {
                0 => edit::delete_selection(document, selection),
                1 => edit::toggle_look(document, selection, Look::BOLD),
                2 => edit::set_style(document, selection, StyleRef::Quote),
                3 => edit::set_style(document, selection, StyleRef::Heading(1)),
                4 => edit::set_style(document, selection, StyleRef::Caption),
                _ => edit::set_alignment(document, selection, Alignment::Center),
            }
        }
        Step::RemoveBlocks(block, other) => {
            let (first, last) = (place(document, block, 0), place(document, other, 0));
            let selection = Selection {
                anchor: first,
                caret: last,
            };
            let (first, last) = document.ordered(selection);
            edit::remove_blocks(document, Selection::at(first), first.node, last.node)
        }
        Step::InsertBox(block) => {
            let outer = Node::container(NodeKind::Callout);
            let beside = document.node(place(document, block, 0).node)?;
            let is_inside = block % 2 == 0 && document.table_at(beside.id).is_some();
            let (outer, after) = match beside.parent.filter(|_| is_inside) {
                Some(cell) => (outer.inside(cell), beside.id),
                None => (outer, document.path(beside.id)[0]),
            };
            let inner = plain("in a box, with some words to wrap").inside(outer.id);
            Transaction::new(vec![
                Operation::InsertNode {
                    after: Some(after),
                    node: Arc::new(outer),
                },
                Operation::InsertNode {
                    after: None,
                    node: Arc::new(inner),
                },
            ])
        }
        Step::ChangeBox(name, value) => {
            let (name, values) = BOX_CHANGES[name];
            let node = first_box(document)?;
            let former = document.node(node)?.attributes.get(name).cloned();
            Transaction::new(vec![Operation::SetAttribute {
                node,
                name: name.into(),
                from: former,
                to: Some(values[value].into()),
            }])
        }
        Step::InsertTable(block, shape) => inserted_table(document, block, shape),
        Step::EditTable(which, other, what) => {
            return edited_table(document, which, other, what);
        }
        Step::ChangeTable(which, name, value) => {
            return changed_table(document, which, name, value);
        }
        Step::Columns(block, other, columns) => {
            let selection = Selection {
                anchor: place(document, block, 0),
                caret: place(document, other, 0),
            };
            let columns = Some(columns).filter(|&columns| columns > 0);
            edit::set_text_columns(document, selection, columns)
        }
        Step::Break(block, kind) => {
            let item = document.path(place(document, block, 0).node)[0];
            let former = document
                .node(item)?
                .attributes
                .get(attribute::BREAK)
                .cloned();
            Transaction::new(vec![Operation::SetAttribute {
                node: item,
                name: attribute::BREAK.into(),
                from: former,
                to: BREAKS[kind].map(Into::into),
            }])
        }
        Step::KeepWithNext(block, keeps) => edit::set_attribute(
            document,
            at(block, 0),
            attribute::KEEP_WITH_NEXT,
            Some(&keeps.into()),
        ),
        Step::List(block, count, what) => list_edit(document, block, count % 4, what),
        Step::Picture(block, size, width) => picture_edit(document, block, size, width),
        Step::Footnote(block, offset, words) => noted(document, at(block, offset), words)?,
        Step::Caption(block, long) => caption_edit(document, block, long)?,
        Step::MoveIntoBox(block) => return moved_into_box(document, block),
        _ => return None,
    })
}

fn picture_edit(document: &Document, block: u32, size: usize, width: u8) -> Transaction {
    let beside = document.node(place(document, block, 0).node).unwrap();
    let width = width % 120;
    if width < 40 && beside.text().is_some() {
        let height = u32::from(width) * 40;
        let mark = picture_mark(PICTURES[size], &[("height", height.into())]);
        let text = beside.text().unwrap();
        let offset = CharOffset(text.len().0 / 2);
        return Transaction::new(vec![Operation::InsertText {
            node: beside.id,
            offset,
            text: Text::marked("\u{FFFC}", mark),
        }]);
    }
    if beside.kind == NodeKind::Image {
        return Transaction::new(vec![Operation::SetAttribute {
            node: beside.id,
            name: "width".into(),
            from: beside.attributes.get("width").cloned(),
            to: (width > 10).then(|| width.into()),
        }]);
    }
    let node = if width >= LINES_FROM {
        Node::horizontal_line()
    } else if width >= CUSTOM_BLOCKS_FROM {
        custom_block(size)
    } else {
        with(picture(PICTURES[size]), "width", width)
    };
    let node = match beside.parent {
        Some(parent) => node.inside(parent),
        None => node,
    };
    Transaction::new(vec![Operation::InsertNode {
        after: Some(beside.id),
        node: Arc::new(node),
    }])
}

fn noted(document: &Document, selection: Selection, words: u8) -> Option<Transaction> {
    let insertion = edit::insert_footnote(document, selection, &Marks::default());
    if insertion.is_empty() {
        return None;
    }
    let caret = insertion.selection_after?;
    let with_note = document.apply(&insertion).ok()?;
    let words = "words of a note ".repeat(usize::from(words % 60) * usize::from(words % 7));
    let typed = edit::insert_text(&with_note, caret, &words);
    let operations = insertion.operations.into_iter().chain(typed.operations);
    Some(Transaction::new(operations.collect()))
}

fn custom_block(size: usize) -> Node {
    let kind = NodeKind::Unknown("acme.ttrpg/portrait".into());
    let words = "several words ".repeat(size);
    with(Node::new(kind, Content::Leaf), "name", words)
}

fn caption_edit(document: &Document, which: u32, long: bool) -> Option<Transaction> {
    let is_picture = |node: &&Arc<Node>| node.kind == NodeKind::Image;
    let pictures: Vec<_> = document.blocks().filter(is_picture).collect();
    let picture = pictures[(which as usize).checked_rem(pictures.len())?];
    let words = if long {
        "a caption of several words ".repeat(20)
    } else {
        "caption".into()
    };
    let node = Node {
        style: StyleRef::Caption,
        ..plain(&words)
    };
    let node = match picture.parent {
        Some(parent) => node.inside(parent),
        None => node,
    };
    Some(Transaction::new(vec![Operation::InsertNode {
        after: Some(picture.id),
        node: Arc::new(node),
    }]))
}

fn list_edit(document: &Document, block: u32, count: u32, what: u8) -> Transaction {
    let anchor = place(document, block, 0);
    let caret = place(document, block.saturating_add(count), 0);
    let entries = Selection { anchor, caret };
    match what {
        0 | 1 => edit::toggle_list(document, entries, ListKind::Number),
        2 => edit::toggle_list(document, entries, ListKind::Bullet),
        3 => edit::toggle_list(document, entries, ListKind::Task),
        4 => edit::toggle_checked(document, entries),
        5 => edit::change_list_level(document, entries, 1),
        6 => edit::change_list_level(document, entries, -1),
        _ => edit::remove_list(document, entries),
    }
}

fn changes_of(entries: &[LogEntry]) -> Changes {
    entries
        .iter()
        .map(|entry| Changes::of(&entry.transaction))
        .collect()
}

fn sheet_of(step: Step) -> Option<Sheet> {
    match step {
        Step::Resize(width) => Some(Sheet::endless(f32::from(width))),
        Step::Pages(columns, landscape) => Some(Sheet::pages(&PageSetup {
            columns,
            landscape,
            ..PageSetup::default()
        })),
        _ => None,
    }
}

fn take(history: &mut History, layout: &mut DocumentLayout, step: Step) {
    let entries: Vec<LogEntry> = match step {
        Step::Undo(times) => (0..times)
            .filter_map(|_| history.undo(0).unwrap())
            .collect(),
        Step::Redo => history.redo(0).unwrap().into_iter().collect(),
        _ => transaction_of(history.document(), step)
            .filter(|transaction| !transaction.is_empty())
            .and_then(|transaction| history.commit(transaction).ok().flatten())
            .into_iter()
            .collect(),
    };
    if !entries.is_empty() {
        layout.update(history.document().clone(), &changes_of(&entries));
    }
    match step {
        Step::Scroll(distance) => layout.scroll_by(f64::from(distance)),
        Step::Background => finish(layout),
        _ => {}
    }
}

fn assert_text_is_found_where_it_is_shown(layout: &mut DocumentLayout) {
    let blocks: Vec<Id> = layout.document().blocks().map(|node| node.id).collect();
    for id in blocks {
        let position = Position::new(id, 0);
        layout.centre(position);
        let caret = layout.caret_rectangle(position).unwrap();
        if is_wider_than_its_cell(layout, id, caret) {
            continue;
        }
        let hit = layout.hit_test(Point {
            x: caret.x + INSIDE_THE_TEXT,
            y: caret.y + (caret.height / 2.0).min(HALF_OF_A_HIGH_LINE),
        });
        assert_eq!(hit.map(|hit| hit.node), Some(id), "{caret:?}");
    }
}

fn is_wider_than_its_cell(layout: &DocumentLayout, id: Id, caret: Rectangle) -> bool {
    let holds = |area: &Rectangle| (area.x..area.right()).contains(&(caret.x + INSIDE_THE_TEXT));
    let ancestors = layout.document().ancestors(id);
    ancestors
        .filter(|node| node.kind == NodeKind::Cell)
        .any(|cell| !layout.cell_areas(cell.id).iter().any(holds))
}

fn places(layout: &mut DocumentLayout) -> Vec<(Id, i64)> {
    layout.scroll_to(0.0);
    let blocks: Vec<Id> = layout.document().blocks().map(|node| node.id).collect();
    blocks
        .into_iter()
        .map(|id| {
            let caret = layout.caret_rectangle(Position::new(id, 0)).unwrap();
            (id, (f64::from(caret.y) * 10.0).round() as i64)
        })
        .collect()
}

fn has_turned_text(document: &Document, id: Id) -> bool {
    let mut ancestors = document.ancestors(id);
    ancestors.any(|node| node.attributes.get(attribute::TEXT_DIRECTION).is_some())
}

fn is_in_first_cells(document: &Document, id: Id) -> bool {
    let mut cells = document
        .ancestors(id)
        .filter(|node| node.kind == NodeKind::Cell);
    cells.all(|cell| document.siblings(cell.parent).first() == Some(&cell.id))
}

fn is_in_merged_cell(document: &Document, id: Id) -> bool {
    let mut ancestors = document.ancestors(id);
    ancestors.any(|node| node.attributes.get(attribute::ROW_SPAN).is_some())
}

fn assert_numbers_stand_apart(numbers: &[GlyphRun]) {
    let areas: Vec<Rectangle> = numbers
        .iter()
        .map(|run| Rectangle {
            x: run.origin.x,
            y: run.origin.y - run.size,
            width: run.glyphs.last().unwrap().x + 1.0,
            height: run.size,
        })
        .collect();
    for (index, one) in areas.iter().enumerate() {
        for other in &areas[index + 1..] {
            let is_beside = one.right() <= other.x || other.right() <= one.x;
            let is_above = one.bottom() <= other.y || other.bottom() <= one.y;
            assert!(is_beside || is_above, "{one:?} {other:?}");
        }
    }
}

fn assert_numbered_in_order(layout: &mut DocumentLayout) {
    layout.scroll_to(0.0);
    layout.set_view_height(layout.content_height() as f32 + 1.0);
    let document = layout.document();
    let is_across = |number: &usize| {
        let node = document.block_at(number - 1).unwrap();
        !has_turned_text(document, node.id)
    };
    let expected = document.blocks().zip(1..);
    let expected = expected.filter(|(node, _)| is_in_first_cells(document, node.id));
    let expected: Vec<usize> = expected
        .map(|(_, number)| number)
        .filter(is_across)
        .collect();
    let frame = numbers_at(layout, 1.0, &NUMBERS);
    let numbers = &frame.layer(Layer::LineNumbers).glyphs;
    assert_numbers_stand_apart(numbers);
    let shown = numbers.iter().map(|run| run.text.parse().unwrap());
    let mut shown: Vec<usize> = shown.filter(is_across).collect();
    shown.sort_unstable();
    let may_give_way = |number: &usize| {
        let node = document.block_at(number - 1).unwrap();
        is_in_merged_cell(document, node.id)
    };
    let expected = expected
        .into_iter()
        .filter(|number| shown.contains(number) || !may_give_way(number));
    assert_eq!(shown, expected.collect::<Vec<_>>());
}

fn assert_like_a_new_one(layout: &mut DocumentLayout, sheet: Sheet) {
    finish(layout);
    let mut fresh = lay_out_on(layout.document(), sheet);
    fresh.set_note_place(layout.note_place());
    finish(&mut fresh);
    assert!((layout.content_height() - fresh.content_height()).abs() < 0.01);
    assert_eq!(layout.page_count(), fresh.page_count());
    assert_eq!(
        layout.room_beside_sheet(true),
        fresh.room_beside_sheet(true)
    );
    assert_eq!(places(layout), places(&mut fresh));
    assert_text_is_found_where_it_is_shown(&mut fresh);
    for top in [0.0, 500.0, 1_500.0] {
        layout.scroll_to(top);
        fresh.scroll_to(top);
        assert_eq!(frame(layout), frame(&fresh));
        for counts_from_caret in [false, true] {
            let numbers = LineNumbers {
                caret: at(layout.document(), layout.document().block_count() / 2, 0),
                counts_from_caret,
                ..NUMBERS
            };
            let [kept, new] = [&*layout, &fresh].map(|layout| numbers_at(layout, 1.0, &numbers));
            assert_eq!(kept, new);
        }
    }
    assert_numbered_in_order(layout);
}

const TYPED_IN_CELLS: [&str; 5] = [
    "x",
    "words that wrap in a cell ",
    "\u{2028}",
    "a long story of many words that goes on over several lines of the cell and further ",
    "",
];

#[derive(Clone, Debug)]
struct RandomRow {
    words: [usize; 3],
    span: usize,
    breaks: bool,
}

#[derive(Clone, Copy, Debug)]
enum Joined {
    ByShortCells,
    ByOneCell,
    InSteps,
}

impl Joined {
    fn span_at(self, row: usize, column: usize, chosen: usize) -> Option<usize> {
        match (self, column) {
            (Self::ByShortCells, 0) => Some(chosen),
            (Self::ByOneCell, 0) => Some(MOST_ROWS),
            (Self::InSteps, 0) => Some(2),
            (Self::InSteps, 1) => Some(if row == 0 { 1 } else { 2 }),
            _ => None,
        }
    }
}

const MOST_ROWS: usize = 50;
const SPANS: [(usize, &str); 4] = [(1, "1"), (2, "2"), (3, "3"), (MOST_ROWS, "50")];

fn tall_table() -> impl Strategy<Value = Document> {
    let row = ([0usize..30, 0..6, 0..6], 1usize..4, any::<bool>());
    let row = row.prop_map(|(words, span, breaks)| RandomRow {
        words,
        span,
        breaks,
    });
    let rows = proptest::collection::vec(row, 10..MOST_ROWS);
    let joined = prop_oneof![
        Just(Joined::ByShortCells),
        Just(Joined::ByOneCell),
        Just(Joined::InSteps)
    ];
    (rows, any::<bool>(), joined)
        .prop_map(|(rows, has_header, joined)| table_of_rows(&rows, has_header, joined))
}

fn table_of_rows(rows: &[RandomRow], has_header: bool, joined: Joined) -> Document {
    let mut free_from = [0; 3];
    let texts = rows.iter().enumerate().map(|(index, row)| {
        let mut cells: Vec<NewCell> = Vec::new();
        for (column, &count) in row.words.iter().enumerate() {
            if free_from[column] > index {
                continue;
            }
            let mut cell = NewCell::from("word ".repeat(count).as_str());
            if let Some(chosen) = joined.span_at(index, column, row.span) {
                let span = chosen.min(rows.len() - index);
                free_from[column] = index + span;
                let written = SPANS.iter().find(|(known, _)| *known == chosen).unwrap();
                cell.attributes.push((attribute::ROW_SPAN, written.1));
            }
            if count == 5 {
                cell.attributes
                    .push((attribute::VERTICAL_ALIGNMENT, "bottom"));
            }
            if let Some(direction) = ["up", "down"].get(count.wrapping_sub(3)) {
                cell.attributes.push((attribute::TEXT_DIRECTION, direction));
            }
            cells.push(cell);
        }
        cells
    });
    let mut nodes = table_nodes(None, texts.collect());
    let of_rows = nodes.iter_mut().filter(|node| node.kind == NodeKind::Row);
    for (index, (node, row)) in of_rows.zip(rows).enumerate() {
        if row.breaks {
            *node = with(node.clone(), attribute::ROW_BREAKS, "true");
        }
        if index == 0 && has_header {
            *node = with(node.clone(), attribute::HEADER, "true");
        }
    }
    nodes.insert(0, plain("before"));
    nodes.push(with(plain("after"), attribute::COLUMNS, 1));
    document_of(nodes)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 100, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn a_layout_kept_up_to_date_equals_a_new_one(steps in steps()) {
        for place in [NotePlace::EndOfChapter, NotePlace::FootOfPage] {
            let document = chapter_with_a_table();
            let mut history = History::new(document.clone(), Id::generate(), Id::generate());
            let mut layout = lay_out(&document);
            layout.set_note_place(place);
            let mut sheet = Sheet::endless(WIDTH);
            let late = Waiting::default();
            for (index, &step) in steps.iter().enumerate() {
                if index % 3 == 1 && !matches!(step, Step::Background) {
                    layout.continue_in_background(&late, &no_wake());
                }
                take(&mut history, &mut layout, step);
                if let Some(new) = sheet_of(step) {
                    layout.set_sheet(new.clone());
                    sheet = new;
                }
                late.finish();
                layout.take_finished();
                let known = layout.document();
                prop_assert_eq!(known, history.document());
            }
            assert_like_a_new_one(&mut layout, sheet);
        }
    }

    #[test]
    fn a_table_that_is_typed_in_equals_a_new_one(
        table in tall_table(),
        columns in 0u8..3,
        typed in proptest::collection::vec((any::<u32>(), 0..TYPED_IN_CELLS.len()), 1..12),
    ) {
        let mut layout = lay_out(&table);
        let sheet = if columns == 0 {
            Sheet::endless(WIDTH)
        } else {
            Sheet::pages(&PageSetup { columns, ..PageSetup::default() })
        };
        layout.set_sheet(sheet.clone());
        finish(&mut layout);
        for (which, text) in typed {
            let document = layout.document().clone();
            let place = if which % 5 == 0 {
                place(&document, 0, 0)
            } else {
                cell_place(&document, which).unwrap()
            };
            let place = Selection::at(place);
            let change = match TYPED_IN_CELLS[text] {
                "" => edit::delete_forward(&document, place, 40),
                text => edit::insert_text(&document, place, text),
            };
            if !change.is_empty() {
                apply(&mut layout, &change);
            }
        }
        assert_like_a_new_one(&mut layout, sheet);
    }
}
