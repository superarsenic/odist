use crate::encoding::assert_encoded;
use crate::formula::assert_calculated;
use crate::numbers::{assert_followed, assert_marks_found};
use crate::pictures::{in_text, own_line};
use crate::sample::{at, comment, everything, paragraph};
use crate::sections::{assert_outline_followed, assert_titles_followed};
use crate::settling::assert_settled;
use odist_core::edit::{
    self, Author, BorderEdges, Outline, Side, SortOrder, TextReplacement, is_followed_by_body,
};
use odist_core::edit::{RevisionError, Versions};
use odist_core::style::{BoxStyleRef, TableStyles};
use odist_core::{
    Alignment, Annotation, AnnotationRole, Bias, BorderPreset, CharOffset, ColorChoice, Document,
    History, Id, ListItem, ListKind, Look, Marks, NamedColor, NodeKind, Numbers, Operation,
    ParagraphBreak, Position, Selection, StyleRef, TableExtent, Transaction, UndoStep, attribute,
};
use proptest::prelude::*;
use std::sync::Arc;

const LARGE_DOCUMENT: usize = 300;

const FORMULAS: [&str; 6] = [
    "SUM(A1:B2)*2",
    "A1+1/3",
    "SUM(ABOVE)",
    "SUM(RIGHT)",
    "B1+A2",
    "",
];

type Choice = [u32; 6];

fn position(document: &Document, block: u32, offset: u32) -> Position {
    let index = block as usize % document.block_count();
    let length = document.block_at(index).unwrap().text_length();
    at(document, index, offset % (length + 1))
}

fn arbitrary_revision(document: &Document, range: Selection, choice: Choice) -> Transaction {
    let [kind, _, _, _, _, detail] = choice;
    let parts = edit::revised_parts(document);
    let nothing = || Transaction::new(Vec::new());
    let create =
        || edit::create_revision(document, range, Id::NIL, 0).unwrap_or_else(|_| nothing());
    if parts.is_empty() || kind % 2 == 0 {
        return create();
    }
    let versions = Versions::of(document).list;
    let version = versions.get(detail as usize / 11 % versions.len().max(1));
    let of_versions = match (detail % 9, version) {
        (0, _) => edit::save_version(document, range, ""),
        (1 | 2, Some(version)) => edit::show_version(document, range, version.id),
        (3, Some(version)) => edit::update_version(document, range, version.id),
        (4, Some(version)) => edit::delete_version(document, range, version.id),
        _ => Err(RevisionError::Unknown),
    };
    if let Ok(changed) = of_versions {
        return changed;
    }
    let part = &parts[detail as usize % parts.len()];
    let revision = part.revisions[detail as usize / 7 % part.revisions.len()].id;
    let changed = if kind % 5 == 0 {
        edit::delete_revision(document, range, part.id, revision)
    } else {
        edit::show_revision(document, range, part.id, revision)
    };
    changed.unwrap_or_else(|_| nothing())
}

fn arbitrary_comment(document: &Document, range: Selection, detail: u32) -> Transaction {
    let author = Author {
        id: Id::NIL,
        name: "Ada",
    };
    let known = edit::comments(document);
    let comment = known.get(detail as usize / 5 % known.len().max(1));
    let changed = match (comment, detail % 5) {
        (Some(comment), 0) => {
            edit::reply_to_comment(document, range, comment.remark.id, author, "Yes", 1)
        }
        (Some(comment), 1) => {
            edit::resolve_comment(document, range, comment.remark.id, !comment.is_resolved)
        }
        (Some(comment), 2) => {
            let reply = comment.replies.first().unwrap_or(&comment.remark);
            edit::delete_comment(document, range, reply.id)
        }
        (Some(comment), 3) => {
            let id = comment.remark.id;
            let revised = edit::create_revision_for_comment(document, range, id, Id::NIL, 0);
            return revised.unwrap_or_else(|_| Transaction::new(Vec::new()));
        }
        _ => edit::add_comment(document, range, author, "Why?", 0),
    };
    changed.unwrap_or_else(|_| Transaction::new(Vec::new()))
}

fn arbitrary_edit(document: &Document, choice: Choice) -> Transaction {
    let [kind, block, offset, other_block, other_offset, detail] = choice;
    let caret = Selection::at(position(document, block, offset));
    let range = Selection {
        anchor: position(document, other_block, other_offset),
        caret: caret.caret,
    };
    let list = ListItem::new(ListKind::Bullet, 1).to_attribute();
    match kind % 105 {
        97..=101 => arbitrary_comment(document, range, detail),
        92..=96 => arbitrary_revision(document, range, [kind / 97, block, offset, 0, 0, detail]),
        0 => edit::insert_text(document, caret, "x🐉"),
        1 => edit::insert_text(document, range, "one\ntwo\nthree"),
        2 | 3 => edit::delete_selection(document, range),
        4 | 5 => edit::delete_backward(document, caret, 1),
        6 => edit::delete_forward(document, caret, 1),
        7 => edit::split_paragraph(document, range, &is_followed_by_body),
        8 | 9 => edit::break_paragraph(document, caret, &is_followed_by_body),
        10 => edit::toggle_look(document, range, Look::BOLD),
        11 => edit::set_style(document, range, StyleRef::Heading(2)),
        12 => edit::set_alignment(document, range, Alignment::Center),
        13 => edit::set_attribute(document, caret, attribute::LIST, Some(&list)),
        14 => edit::set_text_columns(document, range, Some(2)),
        15 => {
            let (start, end) = document.ordered(range);
            edit::remove_blocks(document, caret, start.node, end.node)
        }
        16 => {
            let after = (detail % 4 > 0).then_some(range.anchor.node);
            let blocks = vec![paragraph("new"), paragraph("")];
            edit::insert_blocks(document, caret, after, blocks)
        }
        17 => edit::insert_line_break(document, caret, &Marks::default()),
        18..=20 => edit::insert_footnote(document, range, &Marks::default()),
        21 => edit::annotate(document, range, &comment(), AnnotationRole::Range),
        22 => reply_to_any(document, detail),
        25 => edit::set_style(document, caret, StyleRef::Caption),
        26 => edit::insert_text(document, caret, "Table 3"),
        27 => edit::add_table_caption(document, caret),
        28 => {
            let number = ListItem::new(ListKind::Number, (detail % 3) as u8).to_attribute();
            edit::set_attribute(document, range, attribute::LIST, Some(&number))
        }
        23 | 24 => paste_copy(document, range, caret, choice),
        37 => edit::sum_cells(document, caret),
        38 => edit::set_formula(document, caret, FORMULAS[detail as usize % FORMULAS.len()]),
        39 => edit::insert_text(document, caret, "7"),
        40 => edit::insert_text(document, caret, "1,5"),
        41 => edit::insert_footnote(document, caret, &Marks::default()),
        42 | 43 => {
            let (rows, columns) = (detail as usize % 3 + 1, detail as usize / 3 % 3 + 1);
            edit::insert_table(document, caret, rows, columns)
        }
        44 | 45 => edit::merge_cells(document, range),
        46 => edit::split_cell(document, range),
        47 | 48 => {
            let (rows, columns) = (detail as usize % 3 + 1, detail as usize / 3 % 3 + 1);
            edit::divide_cell(document, caret, rows, columns)
        }
        49 => edit::move_table_rows(document, range, side_of(detail)),
        50 => edit::move_table_columns(document, range, side_of(detail)),
        51 => edit::split_table(document, caret),
        52 => edit::join_tables(document, caret),
        53 => edit::text_to_table(document, range),
        54 => edit::table_to_text(document, caret),
        55 => edit::sort_table_rows(document, range, SortOrder::Descending, &str::cmp),
        56 => edit::set_borders(document, range, BorderEdges::ALL, None),
        57 => edit::apply_table_style(document, range, "blue-stripes", &TableStyles::default()),
        58 => edit::toggle_header_rows(document, range),
        59 => edit::set_column_width(document, range, f64::from(detail % 120) / 100.0),
        60 => edit::toggle_row_breaks(document, range),
        61 => edit::apply_border_preset(document, range, Some(BorderPreset::Outer)),
        62 => edit::toggle_list(document, range, ListKind::Task),
        63 => edit::change_list_level(document, range, if detail % 2 == 0 { 1 } else { -1 }),
        64 => edit::toggle_checked(document, range),
        65 => edit::set_list_start(document, range, Some((detail % 9) as u16)),
        66 => edit::insert_text(document, caret, "1. "),
        67 => edit::start_typed_format(document, caret, &is_followed_by_body),
        68 | 69 => {
            let outline = Outline::of(document, &|style| style.heading_level());
            edit::move_section(document, range, &outline, caret.caret.node, side_of(detail))
        }
        70 | 71 => {
            let kinds = ParagraphBreak::ALL;
            let kind = kinds[detail as usize % kinds.len()];
            edit::insert_break(document, range, kind, &is_followed_by_body)
        }
        72 => edit::remove_breaks(document, range),
        90 => edit::insert_horizontal_line(document, range, &is_followed_by_body),
        91 => edit::insert_text(document, caret, "---"),
        102 => edit::insert_text(document, caret, "# a *b c**"),
        104 => edit::move_paragraphs(document, range, side_of(detail)),
        103 => edit::format_typed_marks(document, caret, &|typed| Some(typed.into())),
        73 | 74 => {
            let styles = BoxStyleRef::BUILT_IN;
            edit::toggle_callout(document, range, styles[detail as usize % styles.len()])
        }
        75 => edit::remove_callout(document, caret),
        76 => edit::insert_beside_callout(document, caret, side_of(detail)),
        77 => edit::set_callout_color(document, caret, Some(ColorChoice::Named(NamedColor::Red))),
        78 | 79 => {
            let pictures = vec![own_line(detail); detail as usize % 2 + 1];
            edit::insert_pictures(document, range, &pictures, &is_followed_by_body)
        }
        80 => edit::set_picture(document, caret, caret.caret.node, &own_line(detail)),
        81 => edit::add_picture_caption(document, caret),
        82 | 83 => {
            let pictures = vec![in_text(detail); detail as usize % 2 + 1];
            edit::insert_pictures_in_text(document, range, &pictures, &Marks::default())
        }
        84 => edit::set_picture_in_text(document, caret, caret.caret, &in_text(detail)),
        85 => edit::move_picture_into_text(document, caret),
        86 => edit::move_picture_onto_own_line(document, caret, &is_followed_by_body),
        87 => edit::set_link(document, range, Some("https://example.org/a")),
        88 => edit::set_link(
            document,
            caret,
            detail.is_multiple_of(2).then_some("https://b.org"),
        ),
        89 => edit::insert_linked_text(document, range, "link", "https://b.org", &Marks::default()),
        35 | 36 => stretch_cell(document, caret, detail),
        30 => edit::insert_table_row(document, caret, side_of(detail)),
        31 => edit::insert_table_column(document, caret, side_of(detail)),
        32 => edit::delete_table_rows(document, caret),
        33 => edit::delete_table_columns(document, caret),
        34 if document.node_count() < LARGE_DOCUMENT => {
            let extent = if detail % 4 < 2 {
                TableExtent::Row
            } else {
                TableExtent::Column
            };
            let part = edit::copy_table_part(document, range, extent);
            edit::insert_table_part(document, caret, &part, extent, side_of(detail))
        }
        _ => {
            let end = document.node(caret.caret.node).unwrap().text_length();
            let replacement = TextReplacement {
                node: caret.caret.node,
                from: caret.caret.offset,
                to: CharOffset(end),
                text: "tiger".into(),
            };
            edit::replace_text(document, range, &[replacement])
        }
    }
}

fn stretch_cell(document: &Document, caret: Selection, detail: u32) -> Transaction {
    let mut around = document.ancestors(caret.caret.node);
    let cell = around.find(|node| node.kind == NodeKind::Cell);
    let stretched = cell.map(|cell| Operation::SetAttribute {
        node: cell.id,
        name: attribute::ROW_SPAN.into(),
        from: cell.attributes.get(attribute::ROW_SPAN).cloned(),
        to: Some((detail % 3 + 2).into()),
    });
    let changes = stretched.filter(|operation| match operation {
        Operation::SetAttribute { from, to, .. } => from != to,
        _ => false,
    });
    Transaction::new(changes.into_iter().collect())
}

fn side_of(detail: u32) -> Side {
    if detail.is_multiple_of(2) {
        Side::Before
    } else {
        Side::After
    }
}

fn paste_copy(
    document: &Document,
    copied: Selection,
    caret: Selection,
    choice: Choice,
) -> Transaction {
    let fragment = edit::copy_fragment(document, copied);
    assert_eq!(fragment.validate(), Ok(()));
    assert_eq!(fragment.annotations().count(), 0);
    assert_marks_found(&fragment);
    if document.node_count() > LARGE_DOCUMENT {
        return Transaction::new(Vec::new());
    }
    let elsewhere = Selection {
        anchor: position(document, choice[5], choice[5] / 7),
        caret: position(document, choice[5] / 3, choice[1]),
    };
    let target = if choice[5].is_multiple_of(2) {
        caret
    } else {
        elsewhere
    };
    edit::paste_fragment(document, target, &fragment)
}

fn reply_to_any(document: &Document, detail: u32) -> Transaction {
    let count = document.annotations().count().max(1);
    let answered = document.annotations().nth(detail as usize % count);
    let replies = answered.map(|record| {
        Operation::InsertAnnotation(Arc::new(Annotation {
            parent: Some(record.id),
            ..comment()
        }))
    });
    Transaction::new(replies.into_iter().collect())
}

fn assert_revised_comments_are_listed(document: &Document) {
    let is_part = |id: Id| {
        let record = document.annotation(id);
        record.is_some_and(|record| &*record.kind == edit::REVISIONS)
    };
    let listed = edit::comments(document);
    for record in document.annotations() {
        if &*record.kind == edit::COMMENT && record.parent.is_some_and(is_part) {
            assert!(listed.iter().any(|known| known.remark.id == record.id));
        }
    }
}

fn assert_captions_in_order(document: &Document) {
    let captions = document
        .blocks()
        .filter(|node| node.style == StyleRef::Caption);
    let numbers = captions.filter_map(|node| {
        let rest = node.text()?.as_str().strip_prefix("Table ")?;
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        (!digits.is_empty()).then_some(digits)
    });
    for (index, number) in numbers.enumerate() {
        assert_eq!(number, (index + 1).to_string());
    }
}

fn with_notes_and_comments() -> Document {
    let mut history = History::new(everything(), Id::generate(), Id::generate());
    for index in [5, 0, 3] {
        let caret = Selection::at(at(history.document(), index, 1));
        let footnote = edit::insert_footnote(history.document(), caret, &Marks::default());
        history.commit(footnote).unwrap();
        let typed = edit::insert_text(history.document(), caret, "ab\ncd");
        history.commit(typed).unwrap();
        let range = Selection {
            anchor: at(history.document(), index, 0),
            caret: at(history.document(), index + 1, 1),
        };
        let annotated =
            edit::annotate(history.document(), range, &comment(), AnnotationRole::Range);
        history.commit(annotated).unwrap();
    }
    history.document().clone()
}

proptest! {
    #[test]
    fn whatever_is_edited_can_be_undone_and_redone(
        choices in proptest::collection::vec(any::<Choice>(), 1..40),
        place in any::<[u32; 2]>(),
    ) {
        let original = with_notes_and_comments();
        let mut watched = Some(position(&original, place[0], place[1]));
        let mut history = History::new(original.clone(), Id::generate(), Id::generate());
        let mut numbers = Numbers::of(&original);
        let mut outline = Outline::of(&original, &|style| style.heading_level());
        for choice in choices {
            let document = history.document();
            let before = document.clone();
            let transaction = arbitrary_edit(document, choice);
            let Some(entry) = history.commit(transaction).unwrap() else {
                continue;
            };
            history.break_undo_group();
            let transaction = entry.transaction;
            assert_followed(&before, history.document(), &mut numbers, &transaction);
            assert_outline_followed(&mut outline, history.document(), &transaction);
            assert_titles_followed(&before, history.document(), &transaction);
            assert_captions_in_order(history.document());
            assert_calculated(history.document());
            watched = watched.and_then(|position| transaction.map_position(position, Bias::After));
            let caret = transaction.selection_after;
            let document = history.document();
            assert_settled(document);
            assert_revised_comments_are_listed(document);
            assert_encoded(&transaction);
            prop_assert!(caret.is_none_or(|selection| document.holds_selection(selection)));
            prop_assert!(watched.is_none_or(|position| document.holds_position(position)));
        }
        let last = history.document().clone();
        loop {
            let before = history.document().clone();
            let Some(entry) = history.undo(0).unwrap() else {
                break;
            };
            let document = history.document();
            assert_followed(&before, document, &mut numbers, &entry.transaction);
            assert_outline_followed(&mut outline, document, &entry.transaction);
        }
        prop_assert_eq!(history.document(), &original);
        while history.redo(0).unwrap().is_some() {
            assert_marks_found(history.document());
        }
        prop_assert_eq!(history.document(), &last);
    }

    #[test]
    fn a_history_that_remembers_its_log_undoes_and_redoes_the_same(
        choices in proptest::collection::vec((any::<Choice>(), 0..6u8), 1..30),
        forgotten in 0..10usize,
    ) {
        let original = with_notes_and_comments();
        let mut history = History::new(original, Id::generate(), Id::generate());
        for (choice, action) in choices {
            match action {
                0 => drop(history.undo(0).unwrap()),
                1 => drop(history.redo(0).unwrap()),
                _ => {
                    let edit = arbitrary_edit(history.document(), choice);
                    history.commit(edit).unwrap();
                }
            }
        }
        let log = history.take_log();
        let starts: Vec<usize> = (0..log.len())
            .filter(|index| log[*index].step == Some(UndoStep::Starts))
            .collect();
        let first = starts.get(forgotten).copied().unwrap_or(0);
        let document = history.document().clone();
        let resumed = History::resume(document, Id::generate(), Id::NIL, 0, None);
        let resumed = resumed.remembering(&log[first..]);
        for is_undo in [true, false] {
            let mut whole = history.clone();
            let mut kept = resumed.clone();
            let turn = |history: &mut History| {
                if is_undo { history.undo(0) } else { history.redo(0) }
            };
            while turn(&mut kept).unwrap().is_some() {
                prop_assert!(turn(&mut whole).unwrap().is_some());
                prop_assert_eq!(kept.document(), whole.document());
            }
            prop_assert!(first > 0 || turn(&mut whole).unwrap().is_none());
        }
    }
}
