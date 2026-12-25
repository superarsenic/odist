#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used)]

mod support;

use scribe_core::edit;
use scribe_core::{Document, Id, Node, NodeKind, PageSetup, Position, Selection, attribute};
use scribe_layout::{DocumentLayout, Movement, NotePlace, Sheet};
use scribe_scene::{Point, Rectangle};
use scribe_text::synthetic_novel;
use support::notes::*;
use support::tables::{NewCell, apply, table_nodes};
use support::*;

const PAGE_MARGIN: f32 = 90.0;
const LINES_ON_A_PAGE: usize = 28;

fn in_columns(document: &Document, columns: u8) -> DocumentLayout {
    placed(document, columns, NotePlace::FootOfPage)
}

fn at_the_end(document: &Document, columns: u8) -> DocumentLayout {
    placed(document, columns, NotePlace::EndOfChapter)
}

fn placed(document: &Document, columns: u8, place: NotePlace) -> DocumentLayout {
    let setup = PageSetup {
        columns,
        ..PageSetup::default()
    };
    let mut layout = lay_out_on(document, Sheet::pages(&setup));
    layout.set_note_place(place);
    finish(&mut layout);
    layout
}

fn on_pages(document: &Document) -> DocumentLayout {
    in_columns(document, 1)
}

fn chapter_with_notes(paragraphs: usize, every: usize, words: usize) -> (Document, Vec<Id>) {
    let texts = synthetic_novel(paragraphs * 100, 5);
    let mut notes = Vec::new();
    let mut body = Vec::new();
    for (index, text) in texts.iter().cycle().take(paragraphs).enumerate() {
        if index % every == 0 {
            let note = Id::generate();
            body.push(with_marks(text, &[note], " and on it goes"));
            notes.push((note, vec![long_note(words)]));
        } else {
            body.push(plain(text));
        }
    }
    let known = notes.iter().map(|(note, _)| *note).collect();
    (with_notes(body, notes), known)
}

fn long_note(words: usize) -> Node {
    note_text(&"words of a note ".repeat(words / 4))
}

fn short_lines(count: usize) -> Vec<Node> {
    (0..count)
        .map(|line| plain(&format!("line {line}")))
        .collect()
}

fn below_lines(count: usize, marked: Vec<Node>, notes: &[Id], words: usize) -> Document {
    let mut body = short_lines(count);
    body.extend(marked);
    body.extend(short_lines(LINES_ON_A_PAGE));
    let notes = notes.iter().map(|note| (*note, vec![long_note(words)]));
    with_notes(body, notes.collect())
}

fn mark_of(document: &Document, note: Id) -> Position {
    let marks = document.footnote_marks();
    marks.iter().find(|(known, _)| *known == note).unwrap().1
}

fn pages_of_lines(layout: &mut DocumentLayout, paragraph: Id) -> Vec<u32> {
    let lines = layout.paragraph(paragraph).unwrap().layout().lines().len();
    let lines = 0..lines;
    lines
        .map(|line| layout.line_area(paragraph, line).unwrap().page.unwrap())
        .collect()
}

fn page_with_notes(layout: &mut DocumentLayout, notes: &[Id]) -> u32 {
    let document = layout.document().clone();
    let mut found = Vec::new();
    for note in notes {
        let page = layout.page_of(mark_of(&document, *note)).unwrap();
        let written = pages_of_lines(layout, first_of(&document, *note));
        assert_eq!(written[0], page);
        assert!(note == notes.last().unwrap() || written.iter().all(|on| *on == page));
        found.push(page);
    }
    assert!(found.iter().all(|page| *page == found[0]));
    found[0]
}

fn body_lines(layout: &mut DocumentLayout) -> Vec<Rectangle> {
    layout.scroll_to(0.0);
    let document = layout.document().clone();
    let mut lines = Vec::new();
    for node in document.blocks() {
        let count = layout.paragraph(node.id).unwrap().layout().lines().len();
        for line in 0..count {
            let shown = layout.line_area(node.id, line).unwrap();
            let page = layout.page_area(shown.page.unwrap()).unwrap();
            assert!(shown.area.y >= page.y + PAGE_MARGIN);
            assert!(shown.area.bottom() <= page.bottom() - PAGE_MARGIN);
            lines.push(shown.area);
        }
    }
    lines
}

fn assert_that_nothing_overlaps(layout: &mut DocumentLayout) {
    let mut lines = body_lines(layout);
    lines.sort_by(|one, other| one.y.total_cmp(&other.y));
    for pair in lines.windows(2) {
        assert!(pair[1].y >= pair[0].bottom() - 0.6, "{pair:?}");
    }
}

fn assert_found(layout: &mut DocumentLayout, place: Position) {
    let caret = layout.caret_rectangle(place).unwrap();
    let hit = layout.hit_test(Point {
        x: caret.x + 0.5,
        y: caret.y + caret.height / 2.0,
    });
    assert_eq!(hit, Some(place));
}

fn assert_like_new(layout: &mut DocumentLayout) {
    let mut fresh = placed(layout.document(), 1, layout.note_place());
    assert_eq!(body_lines(layout), body_lines(&mut fresh));
}

#[test]
fn a_note_stands_at_the_foot_of_the_page_with_its_mark() {
    let (document, notes) = chapter_with_notes(60, 5, 20);
    let mut layout = on_pages(&document);
    for note in notes {
        page_with_notes(&mut layout, &[note]);
        let text = first_of(&document, note);
        for offset in [0, 7] {
            assert_found(&mut layout, Position::new(text, offset));
        }
    }
    assert_that_nothing_overlaps(&mut layout);
}

#[test]
fn a_note_longer_than_a_page_goes_on_at_the_foot_of_the_next_ones() {
    let (document, notes) = chapter_with_notes(40, 40, 1_500);
    let mut layout = on_pages(&document);
    let written = pages_of_lines(&mut layout, first_of(&document, notes[0]));
    assert_eq!(written[0], 0);
    assert!(*written.last().unwrap() >= 2 && written.is_sorted());
    let after = layout.page_of(at(&document, 1, 0));
    assert!(after.unwrap() < *written.last().unwrap());
    assert_that_nothing_overlaps(&mut layout);
}

#[test]
fn a_line_stands_above_the_notes_of_every_page_that_has_some() {
    let (document, notes) = chapter_with_notes(30, 30, 1_500);
    let mut layout = on_pages(&document);
    let written = pages_of_lines(&mut layout, first_of(&document, notes[0]));
    for page in 0..layout.page_count().unwrap().pages {
        let sheet = layout.page_area(page).unwrap();
        layout.scroll_to(layout.top() + f64::from(sheet.y));
        let sheet = layout.page_area(page).unwrap();
        let rules = layout.notes_rule_areas();
        let rules = rules
            .iter()
            .filter(|rule| rule.y > sheet.y && rule.y < sheet.bottom());
        assert_eq!(
            rules.count(),
            usize::from(written.contains(&page)),
            "{page}"
        );
    }
}

#[test]
fn several_marks_on_the_last_lines_of_a_page_keep_their_notes_beside_them() {
    let mut pages = Vec::new();
    for above in 15..40 {
        let notes = ids(3);
        let marked = vec![with_marks("three marks", &notes, " here")];
        let document = below_lines(above, marked, &notes, 40);
        let mut layout = on_pages(&document);
        pages.push(page_with_notes(&mut layout, &notes));
        assert_that_nothing_overlaps(&mut layout);
    }
    assert!(pages.is_sorted() && pages[0] == 0 && *pages.last().unwrap() == 1);
}

#[test]
fn a_mark_moves_to_the_next_page_when_its_note_finds_no_room() {
    let note = ids(1);
    let above = (LINES_ON_A_PAGE - 6..LINES_ON_A_PAGE + 4).find(|above| {
        let plain_line = below_lines(*above, vec![plain("no mark")], &[], 0);
        let mut layout = on_pages(&plain_line);
        layout.page_of(at(&plain_line, above + 1, 0)) == Some(1)
    });
    let above = above.unwrap();
    let marked = vec![with_marks("one mark", &note, "")];
    let document = below_lines(above, marked, &note, 4);
    let mut layout = on_pages(&document);
    assert_eq!(layout.page_of(at(&document, above - 2, 0)), Some(0));
    assert_eq!(page_with_notes(&mut layout, &note), 1);
    let place = Selection::at(at(&document, above, 2));
    for _ in 0..2 {
        let typed = edit::insert_text(layout.document(), place, "x");
        apply(&mut layout, &typed);
        assert_eq!(page_with_notes(&mut layout, &note), 1);
        assert_like_new(&mut layout);
    }
}

fn rows_with_a_mark(note: Id, breaks: &'static str, direction: &'static str) -> Vec<Node> {
    let cell = |text: String| NewCell::from(text.as_str());
    let story = |row| cell(format!("{row} {}", "words in a cell ".repeat(14)));
    let rows = (0..3).map(|row| vec![story(row), cell(row.to_string())]);
    let mut nodes = table_nodes(None, rows.collect());
    let row = nodes.iter().rposition(|node| node.kind == NodeKind::Row);
    let row = row.unwrap();
    nodes[row] = with(nodes[row].clone(), attribute::ROW_BREAKS, breaks);
    let cell = nodes.iter().rposition(|node| node.kind == NodeKind::Cell);
    let cell = cell.unwrap();
    nodes[cell] = with(nodes[cell].clone(), attribute::TEXT_DIRECTION, direction);
    let holder = nodes[cell].id;
    nodes[cell + 1] = with_marks("marked", &[note], "").inside(holder);
    nodes
}

#[test]
fn a_mark_in_a_row_that_may_split_or_not_or_is_turned_has_its_note_on_its_page() {
    let mut pages = Vec::new();
    for (breaks, direction) in [("true", "across"), ("false", "across"), ("false", "up")] {
        for above in 0..LINES_ON_A_PAGE {
            let notes = ids(1);
            let rows = rows_with_a_mark(notes[0], breaks, direction);
            let document = below_lines(above, rows, &notes, 60);
            let mut layout = on_pages(&document);
            pages.push(page_with_notes(&mut layout, &notes));
            let text = Position::new(first_of(&document, notes[0]), 5);
            assert_found(&mut layout, text);
            body_lines(&mut layout);
        }
    }
    assert!(pages.contains(&0) && pages.contains(&1));
}

#[test]
fn the_note_of_a_repeated_header_row_stands_only_on_its_first_page() {
    let note = Id::generate();
    let rows = (0..90).map(|row| vec![NewCell::from(format!("row {row}").as_str())]);
    let mut nodes = table_nodes(None, rows.collect());
    nodes[1] = with(nodes[1].clone(), attribute::HEADER, "true");
    let holder = nodes[2].id;
    nodes[3] = with_marks("header", &[note], "").inside(holder);
    let table = nodes[0].id;
    let marked = with_notes(nodes.clone(), vec![(note, vec![long_note(4)])]);
    let mut layout = on_pages(&marked);
    assert_eq!(page_with_notes(&mut layout, &[note]), 0);
    let rows_on = |layout: &mut DocumentLayout, page| {
        let document = layout.document().clone();
        let blocks = document.blocks().map(|node| Position::new(node.id, 0));
        let in_table = blocks.filter(|place| document.table_at(place.node).is_some());
        in_table
            .filter(|place| layout.page_of(*place) == Some(page))
            .count()
    };
    let shown = [0, 1].map(|page| rows_on(&mut layout, page));
    let mut plain_table = nodes;
    plain_table[3] = plain("header").inside(holder);
    assert_eq!(plain_table[0].id, table);
    let mut without = on_pages(&document_of(plain_table));
    let expected = [0, 1].map(|page| rows_on(&mut without, page));
    assert!(shown[0] < expected[0]);
    assert_eq!(shown[1], expected[1]);
}

#[test]
fn a_mark_in_a_box_has_its_note_on_its_page() {
    let mut pages = Vec::new();
    for above in 10..36 {
        let notes = ids(2);
        let around = Node::container(NodeKind::Callout);
        let inside = [
            with_marks("in a box", &notes[..1], ""),
            with_marks("and below", &notes[1..], ""),
        ];
        let id = around.id;
        let marked = std::iter::once(around).chain(inside.map(|node| node.inside(id)));
        let document = below_lines(above, marked.collect(), &notes, 30);
        let mut layout = on_pages(&document);
        for note in notes {
            pages.push(page_with_notes(&mut layout, &[note]));
        }
        assert_that_nothing_overlaps(&mut layout);
    }
    assert!(pages.contains(&0) && pages.contains(&1));
}

#[test]
fn notes_use_the_whole_width_below_several_columns() {
    let (document, notes) = chapter_with_notes(60, 6, 60);
    let mut layout = in_columns(&document, 3);
    let mut full = on_pages(&document);
    for note in &notes {
        page_with_notes(&mut layout, &[*note]);
        let text = first_of(&document, *note);
        let count = pages_of_lines(&mut layout, text).len();
        assert_eq!(count, pages_of_lines(&mut full, text).len());
        assert_found(&mut layout, Position::new(text, 3));
        assert_found(&mut layout, mark_of(&document, *note));
    }
}

#[test]
fn a_table_and_a_box_in_a_note_can_be_reached() {
    let note = Id::generate();
    let around = Node::container(NodeKind::Callout);
    let id = around.id;
    let mut blocks = vec![note_text("first"), around, plain("boxed").inside(id)];
    let rows = support::tables::cells(&[&["aaa", "bbb"], &["ccc", "ddd"]]);
    blocks.extend(table_nodes(None, rows));
    let mut body = short_lines(5);
    body.push(with_marks("marked", &[note], ""));
    body.extend(short_lines(60));
    let document = with_notes(body, vec![(note, blocks)]);
    let mut layout = on_pages(&document);
    let in_note = document
        .blocks()
        .filter(|node| document.footnote_holding(node.id).is_some());
    let mut count = 0;
    for node in in_note {
        let place = Position::new(node.id, 1);
        assert_eq!(layout.page_of(place), Some(0));
        assert_found(&mut layout, place);
        count += 1;
    }
    assert_eq!(count, 6);
}

#[test]
fn a_note_without_a_mark_stands_on_the_last_page() {
    let known = Id::generate();
    let document = with_notes(short_lines(50), vec![(known, vec![long_note(8)])]);
    let mut layout = on_pages(&document);
    let last = layout.page_of(at(&document, 49, 0));
    let text = first_of(&document, known);
    assert_eq!(layout.page_of(Position::new(text, 0)), last);
}

#[test]
fn typing_in_a_long_chapter_with_notes_places_only_what_is_near() {
    let (document, notes) = chapter_with_notes(600, 3, 24);
    let mut layout = on_pages(&document);
    let places = [
        at(&document, 301, 4),
        mark_of(&document, notes[90]),
        Position::new(first_of(&document, notes[100]), 9),
    ];
    for place in places {
        let before = (layout.paragraphs_laid_out(), layout.items_placed());
        let typed = edit::insert_text(layout.document(), Selection::at(place), "i");
        apply(&mut layout, &typed);
        assert_eq!(layout.paragraphs_laid_out(), before.0 + 1);
        let placed = layout.items_placed() - before.1;
        assert!(placed < 400, "{placed}");
        assert!(layout.is_finished());
    }
    assert_like_new(&mut layout);
}

#[test]
fn up_and_down_keep_to_the_text_or_the_notes() {
    let (document, notes) = chapter_with_notes(40, 4, 40);
    let mut layout = on_pages(&document);
    let texts = document.blocks().map(|node| node.id);
    let body: Vec<Id> = texts
        .filter(|id| document.footnote_holding(*id).is_none())
        .collect();
    let mut place = at(&document, 0, 0);
    let mut seen = vec![place.node];
    for _ in 0..2_000 {
        let next = layout.moved(place, Movement::Down, None);
        if next == place || document.footnote_holding(next.node).is_some() {
            break;
        }
        place = next;
        if seen.last() != Some(&place.node) {
            seen.push(place.node);
        }
    }
    assert_eq!(seen, body);
    let first = Position::new(first_of(&document, notes[0]), 0);
    assert_eq!(
        layout.moved(first, Movement::Up, None).node,
        body[body.len() - 1]
    );
}

fn body_and_notes(document: &Document) -> [Vec<Id>; 2] {
    let ids = document.blocks().map(|node| node.id);
    let (notes, body) = ids.partition(|id| document.footnote_holding(*id).is_some());
    [body, notes]
}

#[test]
fn notes_stand_at_the_end_of_the_chapter_unless_another_place_is_chosen() {
    let (document, _) = chapter_with_notes(60, 5, 200);
    let mut layout = lay_out_on(&document, Sheet::pages(&PageSetup::default()));
    finish(&mut layout);
    assert_eq!(layout.note_place(), NotePlace::EndOfChapter);
    let [body, notes] = body_and_notes(&document);
    let last_of_text = *pages_of_lines(&mut layout, body[body.len() - 1])
        .last()
        .unwrap();
    let pages: Vec<u32> = notes
        .iter()
        .flat_map(|note| pages_of_lines(&mut layout, *note))
        .collect();
    assert!(pages.is_sorted() && pages[0] >= last_of_text);
    assert!(*pages.last().unwrap() > pages[0] + 1);
    assert_that_nothing_overlaps(&mut layout);
    for note in notes {
        assert_found(&mut layout, Position::new(note, 6));
    }
}

fn rules_on_all_pages(layout: &mut DocumentLayout) -> Vec<(u32, Rectangle)> {
    let mut rules = Vec::new();
    for page in 0..layout.page_count().unwrap().pages {
        layout.scroll_to(0.0);
        let sheet = layout.page_area(page).unwrap();
        layout.scroll_to(f64::from(sheet.y));
        let sheet = layout.page_area(page).unwrap();
        let shown = layout.notes_rule_areas().into_iter();
        let on_page = shown.filter(|rule| rule.y > sheet.y && rule.y < sheet.bottom());
        rules.extend(on_page.map(|rule| (page, rule)));
    }
    rules
}

#[test]
fn the_line_above_the_notes_at_the_end_stays_with_the_first_note() {
    let mut pages = Vec::new();
    for above in 0..LINES_ON_A_PAGE {
        let note = ids(1);
        let document = below_lines(above, vec![with_marks("mark", &note, "")], &note, 8);
        let mut layout = at_the_end(&document, 1);
        let rules = rules_on_all_pages(&mut layout);
        assert_eq!(rules.len(), 1);
        let text = Position::new(first_of(&document, note[0]), 0);
        assert_eq!(layout.page_of(text), Some(rules[0].0));
        layout.centre(text);
        let rule = layout.notes_rule_areas()[0];
        let caret = layout.caret_rectangle(text).unwrap();
        assert!((10.0..20.0).contains(&(caret.y - rule.bottom())));
        pages.push(rules[0].0);
    }
    assert!(pages.contains(&1) && pages.contains(&2));
}

#[test]
fn notes_at_the_end_follow_the_columns_of_the_page() {
    let (document, notes) = chapter_with_notes(12, 2, 60);
    let mut layout = at_the_end(&document, 2);
    let mut whole = at_the_end(&document, 1);
    let text = first_of(&document, notes[0]);
    let lines = pages_of_lines(&mut layout, text).len();
    assert!(lines > pages_of_lines(&mut whole, text).len());
    let start = layout.line_area(text, 0).unwrap();
    layout.centre(Position::new(text, 0));
    let rule = layout.notes_rule_areas()[0];
    let caret = layout.caret_rectangle(Position::new(text, 0)).unwrap();
    assert!(rule.x <= caret.x && caret.x < rule.right());
    assert_eq!(rule.x > 100.0, start.column == 1);
    let [wide] = whole.notes_rule_areas()[..] else {
        panic!("one line above the notes")
    };
    assert!(rule.width < wide.width / 1.9);
}

#[test]
fn another_place_for_the_notes_gives_the_same_as_a_new_layout() {
    let (document, notes) = chapter_with_notes(40, 4, 60);
    let mut layout = on_pages(&document);
    for place in [NotePlace::EndOfChapter, NotePlace::FootOfPage] {
        layout.set_note_place(place);
        finish(&mut layout);
        let mut fresh = placed(&document, 1, place);
        assert_eq!(body_lines(&mut layout), body_lines(&mut fresh));
        assert_eq!(layout.page_count(), fresh.page_count());
    }
    let mut pageless = lay_out_all(&document);
    let before = frame(&pageless);
    pageless.set_note_place(NotePlace::FootOfPage);
    assert_eq!(frame(&pageless), before);
    assert_eq!(notes.len(), 10);
}

#[test]
fn a_letter_places_almost_nothing_again_when_the_notes_are_at_the_end() {
    let (document, notes) = chapter_with_notes(600, 3, 24);
    let mut layout = at_the_end(&document, 1);
    let places = [
        at(&document, 301, 4),
        mark_of(&document, notes[90]),
        Position::new(first_of(&document, notes[100]), 9),
    ];
    for place in places {
        let before = (layout.paragraphs_laid_out(), layout.items_placed());
        let typed = edit::insert_text(layout.document(), Selection::at(place), "i");
        apply(&mut layout, &typed);
        assert_eq!(layout.paragraphs_laid_out(), before.0 + 1);
        let with_its_note = 2;
        assert!(layout.items_placed() <= before.1 + with_its_note);
    }
    assert_like_new(&mut layout);
}
