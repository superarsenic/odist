#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used)]

mod support;

use odist_core::{
    Document, Id, ListItem, ListKind, Node, PageSetup, Selection, Transaction, attribute, edit,
};
use odist_layout::{Changes, Composition, DocumentLayout, Sheet};
use odist_scene::{Layer, Point, Rectangle};
use support::tables::{NewCell, between, cells, set, table_nodes};
use support::*;

const WORDS: &str = "some words that are repeated until they wrap some words that are repeated \
                     until they wrap some words that are repeated until they wrap";
const HEBREW: &str = "שלום עולם";
const KINDS: [ListKind; 3] = [ListKind::Bullet, ListKind::Number, ListKind::Task];

fn entry(text: &str, item: ListItem) -> Node {
    with(plain(text), attribute::LIST, item.to_attribute())
}

fn numbered(text: &str) -> Node {
    entry(text, ListItem::new(ListKind::Number, 0))
}

fn id_at(layout: &DocumentLayout, block: usize) -> Id {
    layout.document().block_at(block).unwrap().id
}

fn marker(layout: &mut DocumentLayout, block: usize) -> Option<Rectangle> {
    layout.marker_area(id_at(layout, block))
}

fn caret(layout: &mut DocumentLayout, block: usize, offset: u32) -> Rectangle {
    let position = at(layout.document(), block, offset);
    layout.caret_rectangle(position).unwrap()
}

fn middle(area: Rectangle) -> Point {
    Point {
        x: area.x + area.width / 2.0,
        y: area.y + area.height / 2.0,
    }
}

fn apply(layout: &mut DocumentLayout, transaction: &Transaction) {
    support::tables::apply(layout, transaction);
}

fn labels(layout: &DocumentLayout) -> Vec<String> {
    let shown = frame(layout);
    let glyphs = &shown.layer(Layer::Text).glyphs;
    let labels = glyphs.iter().map(|run| run.text.to_string());
    labels
        .filter(|text| text.ends_with('.') || "•◦▪✓".contains(text.as_str()))
        .collect()
}

#[test]
fn markers_stand_beside_the_first_line_and_the_text_wraps_inside_its_indent() {
    for sheet in [Sheet::endless(WIDTH), Sheet::pages(&PageSetup::default())] {
        let mut layout = lay_out_on(&document_of(vec![plain(WORDS)]), sheet.clone());
        let plain = caret(&mut layout, 0, 0).x;
        assert_eq!(marker(&mut layout, 0), None);
        for kind in KINDS {
            let document = document_of(vec![entry(WORDS, ListItem::new(kind, 0))]);
            let mut layout = lay_out_on(&document, sheet.clone());
            let marker = marker(&mut layout, 0).unwrap();
            let first = caret(&mut layout, 0, 0);
            assert_eq!(first.x, plain + 2.0 * layout_size(&layout));
            assert!(marker.width > 0.0);
            assert!(marker.right() < first.x);
            assert!(marker.x >= plain);
            assert!((first.y..first.bottom()).contains(&middle(marker).y));
            let id = id_at(&layout, 0);
            let written = layout.paragraph(id).unwrap();
            let second = written.layout().lines()[1].start;
            assert_eq!(caret(&mut layout, 0, second.0).x, first.x);
            let on_marker = layout.hit_test(middle(marker));
            assert_eq!(on_marker, Some(at(layout.document(), 0, 0)));
        }
    }
}

fn layout_size(_: &DocumentLayout) -> f32 {
    let styles = odist_core::StyleSheet::default().resolved().clone();
    let body = styles.paragraph(odist_core::StyleRef::Body).font_size;
    odist_layout::layout_units(body)
}

#[test]
fn deeper_entries_stand_further_in_and_keep_some_room_for_their_text() {
    let deepest = odist_core::LIST_LEVEL_COUNT;
    let nodes = (0..deepest).map(|level| entry(WORDS, ListItem::new(ListKind::Bullet, level)));
    let document = document_of(nodes.collect());
    for width in [WIDTH, 200.0] {
        let mut layout = lay_out_on(&document, Sheet::endless(width));
        let carets: Vec<_> = (0..usize::from(deepest))
            .map(|block| caret(&mut layout, block, 0).x)
            .collect();
        assert!(carets.windows(2).all(|pair| pair[0] <= pair[1] + 0.01));
        assert!(carets[0] < carets[1]);
        assert!(carets.iter().all(|x| *x <= width * 0.6 + 0.1));
    }
}

#[test]
fn markers_of_right_to_left_text_stand_on_its_right() {
    for kind in KINDS {
        let document = document_of(vec![entry(HEBREW, ListItem::new(kind, 0))]);
        let mut layout = lay_out(&document);
        let marker = marker(&mut layout, 0).unwrap();
        let first = caret(&mut layout, 0, 0);
        assert!(marker.x > first.x);
        assert!(marker.right() <= WIDTH);
    }
}

#[test]
fn markers_follow_centred_text() {
    let centred = with(numbered("text"), attribute::ALIGNMENT, "center");
    let mut layout = lay_out(&document_of(vec![numbered("text"), centred]));
    let [start, centred] = [0, 1].map(|block| {
        let marker = marker(&mut layout, block).unwrap();
        (marker.x, caret(&mut layout, block, 0).x - marker.right())
    });
    assert!(centred.0 > start.0 + 100.0);
    assert_near(centred.1.into(), start.1.into(), 0.1);
}

#[test]
fn an_empty_entry_shows_its_marker_and_a_continuation_shows_none() {
    let mut layout = lay_out(&document_of(vec![
        numbered(""),
        entry("more", ListItem::new(ListKind::Continuation, 0)),
    ]));
    let marker_of_empty = marker(&mut layout, 0).unwrap();
    let [empty, more] = [0, 1].map(|block| caret(&mut layout, block, 0).x);
    assert!(marker_of_empty.right() < empty);
    assert_eq!(empty, more);
    assert_eq!(marker(&mut layout, 1), None);
}

#[test]
fn entries_of_a_list_stand_close_together() {
    let gap = |layout: &mut DocumentLayout, block: usize| {
        caret(layout, block + 1, 0).y - caret(layout, block, 0).bottom()
    };
    let mut layout = lay_out(&document_of(vec![
        plain("a"),
        numbered("b"),
        numbered("c"),
        plain("d"),
        plain("e"),
    ]));
    let gaps = [0, 1, 2, 3].map(|block| gap(&mut layout, block));
    assert_eq!(gaps[0], gaps[3]);
    assert_eq!(gaps[2], gaps[3]);
    assert!(gaps[1] < gaps[3]);
    let last = id_at(&layout, 3);
    set_list(&mut layout, last, Some(ListItem::new(ListKind::Task, 0)));
    assert_eq!(gap(&mut layout, 2), gaps[1]);
    let middle_entry = id_at(&layout, 2);
    set_list(&mut layout, middle_entry, None);
    assert_eq!(gap(&mut layout, 1), gaps[3]);
    assert_eq!(gap(&mut layout, 2), gaps[3]);
}

fn set_list(layout: &mut DocumentLayout, node: Id, item: Option<ListItem>) {
    let from = layout.document().node(node).unwrap().attributes.clone();
    let change = Transaction::new(vec![odist_core::Operation::SetAttribute {
        node,
        name: attribute::LIST.into(),
        from: from.get(attribute::LIST).cloned(),
        to: item.map(ListItem::to_attribute),
    }]);
    apply(layout, &change);
}

#[test]
fn an_indent_of_the_first_line_is_ignored_in_a_list() {
    let indented = |node: Node| with(node, attribute::FIRST_LINE_INDENT, 36);
    let mut layout = lay_out(&document_of(vec![
        indented(plain("a")),
        plain("a"),
        numbered("a"),
        indented(numbered("a")),
    ]));
    let carets = [0, 1, 2, 3].map(|block| caret(&mut layout, block, 0).x);
    assert!(carets[0] > carets[1]);
    assert_eq!(carets[2], carets[3]);
}

#[test]
fn markers_are_drawn_on_the_baseline_of_their_text() {
    let item = ListItem {
        start: Some(4),
        ..ListItem::new(ListKind::Number, 0)
    };
    let layout = lay_out(&document_of(vec![
        entry("four", item),
        entry("inner", ListItem::new(ListKind::Bullet, 1)),
        numbered("five"),
    ]));
    assert_eq!(labels(&layout), ["4.", "◦", "5."]);
    let shown = frame(&layout);
    let origin = |text: &str| {
        let glyphs = &shown.layer(Layer::Text).glyphs;
        let run = glyphs.iter().find(|run| &*run.text == text).unwrap();
        run.origin
    };
    assert_eq!(origin("4.").y, origin("four").y);
    let ring_is_lower_by = origin("◦").y - origin("inner").y;
    assert!((1.0..3.0).contains(&ring_is_lower_by), "{ring_is_lower_by}");
    assert!(origin("5.").x < origin("five").x);
}

#[test]
fn a_ring_is_as_large_as_a_bullet_and_stands_at_the_same_height() {
    const OF_BULLET: (f32, f32) = (0.211, 0.501);
    const OF_RING: (f32, f32) = (0.241, 0.483);
    let layout = lay_out(&document_of(vec![
        entry("a", ListItem::new(ListKind::Bullet, 0)),
        entry("b", ListItem::new(ListKind::Bullet, 1)),
    ]));
    let shown = frame(&layout);
    let run = |text: &str| {
        let glyphs = &shown.layer(Layer::Text).glyphs;
        glyphs.iter().find(|run| &*run.text == text).unwrap()
    };
    let above_text = |marker: &str, text: &str, (bottom, top): (f32, f32)| {
        let lowered = run(marker).origin.y - run(text).origin.y;
        [bottom, top].map(|edge| f64::from(edge * run(marker).size - lowered))
    };
    let bullet = above_text("•", "a", OF_BULLET);
    let ring = above_text("◦", "b", OF_RING);
    assert_near(bullet[0], ring[0], 0.75);
    assert_near(bullet[1], ring[1], 0.75);
}

#[test]
fn a_task_is_a_box_with_a_tick_when_it_is_done() {
    let open = ListItem::new(ListKind::Task, 0);
    let done = ListItem {
        checked: true,
        ..open
    };
    let mut layout = lay_out(&document_of(vec![entry("open", open)]));
    let edges = |layout: &DocumentLayout| frame(layout).layer(Layer::Borders).fills.clone();
    assert_eq!(edges(&layout).len(), 4);
    assert!(labels(&layout).is_empty());
    let area = marker(&mut layout, 0).unwrap();
    assert_near(area.width.into(), area.height.into(), 0.001);
    for edge in edges(&layout) {
        assert!(edge.area.x >= area.x + 99.0 && edge.area.right() <= area.right() + 101.0);
        assert!(edge.area.width.min(edge.area.height) >= 1.0);
        assert_eq!(edge.area.x.fract(), 0.0);
        assert_eq!(edge.area.y.fract(), 0.0);
    }
    let task = id_at(&layout, 0);
    set_list(&mut layout, task, Some(done));
    assert_eq!(labels(&layout), ["✓"]);
    assert_eq!(edges(&layout).len(), 4);
}

#[test]
fn the_box_of_a_task_is_found_under_the_mouse() {
    let mut layout = lay_out(&document_of(vec![
        entry("task", ListItem::new(ListKind::Task, 0)),
        numbered("number"),
    ]));
    let task = id_at(&layout, 0);
    let area = marker(&mut layout, 0).unwrap();
    assert_eq!(layout.task_at(middle(area)), Some(task));
    let beside = |distance: f32| Point {
        x: area.x - distance,
        y: middle(area).y,
    };
    assert_eq!(layout.task_at(beside(3.0)), Some(task));
    assert_eq!(layout.task_at(beside(6.0)), None);
    let text = middle(caret(&mut layout, 0, 2));
    assert_eq!(layout.task_at(text), None);
    let number = middle(marker(&mut layout, 1).unwrap());
    assert_eq!(layout.task_at(number), None);
}

#[test]
fn a_new_entry_renumbers_only_what_follows_in_its_list() {
    let mut nodes: Vec<Node> = (0..6).map(|_| numbered("entry")).collect();
    nodes.push(plain("between"));
    nodes.extend((0..3).map(|_| numbered("other")));
    let mut layout = lay_out_all(&document_of(nodes));
    let before = layout.paragraphs_laid_out();
    let document = layout.document().clone();
    let split = edit::split_paragraph(&document, Selection::at(at(&document, 2, 3)), &|_| true);
    apply(&mut layout, &split);
    finish(&mut layout);
    let expected = ["1.", "2.", "3.", "4.", "5.", "6.", "7.", "1.", "2.", "3."];
    assert_eq!(labels(&layout), expected);
    assert_eq!(layout.paragraphs_laid_out(), before + 2);
    let document = layout.document().clone();
    let before = layout.paragraphs_laid_out();
    let typed = edit::insert_text(&document, Selection::at(at(&document, 0, 1)), "x");
    apply(&mut layout, &typed);
    assert!(layout.is_finished());
    assert_eq!(layout.paragraphs_laid_out(), before + 1);
}

#[test]
fn text_being_composed_in_a_renumbered_entry_stays() {
    let nodes = vec![numbered("one"), numbered("two")];
    let mut layout = lay_out(&document_of(nodes));
    let composed_at = at(layout.document(), 1, 1);
    let shown_text = |layout: &DocumentLayout| {
        let shown = frame(layout);
        let glyphs = &shown.layer(Layer::Text).glyphs;
        glyphs.iter().map(|run| &*run.text).collect::<String>()
    };
    layout.set_composition(Some(Composition {
        position: composed_at,
        text: "xyz".into(),
        caret: 3,
    }));
    let first = id_at(&layout, 0);
    set_list(&mut layout, first, None);
    assert_eq!(shown_text(&layout), "one".to_owned() + "1.txyzwo");
    layout.set_composition(None);
    let item = ListItem::new(ListKind::Number, 0);
    set_list(&mut layout, first, Some(item));
    assert_eq!(shown_text(&layout), "1.one2.two");
}

#[test]
fn numbers_changed_during_background_work_are_laid_out_again() {
    let nodes = (0..90).map(|_| numbered("entry")).collect();
    let mut layout = lay_out(&document_of(nodes));
    let waiting = Waiting::default();
    layout.continue_in_background(&waiting, &no_wake());
    let first = id_at(&layout, 0);
    set_list(&mut layout, first, None);
    waiting.finish();
    layout.take_finished();
    assert!(!layout.is_finished());
    layout.continue_in_background(&waiting, &no_wake());
    waiting.finish();
    layout.take_finished();
    assert!(layout.is_finished());
    layout.scroll_to(f64::MAX);
    assert_eq!(labels(&layout).last().unwrap(), "89.");
}

#[test]
fn an_entry_without_its_first_line_in_view_shows_no_marker() {
    let long = WORDS.repeat(40);
    let mut layout = lay_out(&document_of(vec![numbered(&long)]));
    assert_eq!(labels(&layout), ["1."]);
    layout.scroll_to(300.0);
    assert!(labels(&layout).is_empty());
}

fn first_cell_with(nodes: Vec<Node>, direction: Option<&'static str>) -> Document {
    let mut rows = cells(&[&["a", "b"], &["c", "d"]]);
    if let Some(direction) = direction {
        rows[0][0].attributes = vec![(attribute::TEXT_DIRECTION, direction)];
    }
    let mut table = table_nodes(None, rows);
    let place = table.iter().position(|node| node.text().is_some()).unwrap();
    let cell = table[place].parent.unwrap();
    let inside: Vec<Node> = nodes.into_iter().map(|node| node.inside(cell)).collect();
    table.splice(place..=place, inside);
    between(table)
}

#[test]
fn a_list_in_a_cell_counts_for_itself() {
    let document = first_cell_with(vec![numbered("one"), numbered("two")], None);
    let mut layout = lay_out(&document);
    assert_eq!(labels(&layout), ["1.", "2."]);
    let cell = layout.document().node(id_at(&layout, 1)).unwrap().parent;
    let area = layout.cell_areas(cell.unwrap())[0];
    let marker = marker(&mut layout, 2).unwrap();
    assert!(area.contains(middle(marker)));
}

#[test]
fn turned_text_has_neither_markers_nor_indents() {
    let indented = with(numbered("one"), attribute::INDENT_START, 40);
    let [mut listed, mut unlisted] = [vec![indented], vec![plain("one")]].map(|nodes| {
        let mut layout = lay_out(&first_cell_with(nodes, Some("up")));
        finish(&mut layout);
        layout
    });
    assert!(labels(&listed).is_empty());
    assert_eq!(marker(&mut listed, 1), None);
    assert_eq!(caret(&mut listed, 1, 0), caret(&mut unlisted, 1, 0));
    let cell = listed.document().node(id_at(&listed, 1)).unwrap().parent;
    let point = middle(listed.cell_areas(cell.unwrap())[0]);
    assert_eq!(listed.task_at(point), None);
}

#[test]
fn a_header_repeated_on_the_next_page_keeps_its_marker() {
    let mut rows: Vec<Vec<NewCell>> = (0..80).map(|_| vec!["row".into()]).collect();
    rows[0][0] = "head".into();
    let mut nodes = table_nodes(None, rows);
    nodes[1] = with(nodes[1].clone(), attribute::HEADER, "true");
    let place = nodes.iter().position(|node| node.text().is_some()).unwrap();
    let item = ListItem::new(ListKind::Number, 0).to_attribute();
    nodes[place] = with(nodes[place].clone(), attribute::LIST, item);
    let mut layout = lay_out_on(&between(nodes), Sheet::pages(&PageSetup::default()));
    finish(&mut layout);
    layout.scroll_to(1_100.0);
    let shown = frame(&layout);
    let repeated = &shown.layer(Layer::RepeatedRows).glyphs;
    assert!(repeated.iter().any(|run| &*run.text == "1."));
}

#[test]
fn a_changed_alignment_name_does_not_disturb_the_list() {
    let mut layout = lay_out(&document_of(vec![numbered("one"), numbered("two")]));
    let second = id_at(&layout, 1);
    set(&mut layout, second, attribute::ALIGNMENT, "end");
    assert_eq!(labels(&layout), ["1.", "2."]);
}

#[test]
fn turned_entries_of_a_list_stand_close_together() {
    let distance = |nodes: Vec<Node>| {
        let mut layout = lay_out(&first_cell_with(nodes, Some("up")));
        caret(&mut layout, 2, 0).x - caret(&mut layout, 1, 0).x
    };
    for space in [attribute::SPACE_BEFORE, attribute::SPACE_AFTER] {
        let two = |node: fn(&str) -> Node| {
            vec![with(node("one"), space, 30), with(node("two"), space, 30)]
        };
        let entries = distance(two(numbered));
        assert!(distance(two(plain)) >= entries + 39.0);
    }
}

#[test]
fn composed_text_out_of_view_appears_and_goes_while_numbers_change() {
    let nodes = (0..90).map(|_| numbered("entry")).collect();
    let mut layout = lay_out_all(&document_of(nodes));
    let (first, last) = (id_at(&layout, 0), id_at(&layout, 89));
    let composition = Composition {
        position: at(layout.document(), 89, 5),
        text: "xyz".into(),
        caret: 3,
    };
    let shown_length = |layout: &mut DocumentLayout| {
        let written = layout.paragraph(last).unwrap();
        written.layout().len().0
    };
    layout.set_composition(Some(composition));
    set_list(&mut layout, first, None);
    assert_eq!(shown_length(&mut layout), 8);
    layout.set_composition(None);
    let item = ListItem::new(ListKind::Number, 0);
    set_list(&mut layout, first, Some(item));
    assert_eq!(shown_length(&mut layout), 5);
}

#[test]
fn the_bundled_fonts_hold_the_markers_of_every_level() {
    let done = ListItem {
        checked: true,
        ..ListItem::new(ListKind::Task, 0)
    };
    let levels = 0..odist_core::LIST_LEVEL_COUNT;
    let of_kind = |kind| levels.clone().map(move |level| ListItem::new(kind, level));
    let items = of_kind(ListKind::Bullet).chain(of_kind(ListKind::Number));
    let nodes = items.chain([done]).map(|item| entry("", item)).collect();
    let layout = lay_out(&document_of(nodes));
    let shown = frame(&layout);
    let runs = &shown.layer(Layer::Text).glyphs;
    assert_eq!(
        runs.len(),
        2 * usize::from(odist_core::LIST_LEVEL_COUNT) + 1
    );
    let is_missing = |run: &&odist_scene::GlyphRun| run.glyphs.iter().any(|at| at.glyph == 0);
    let missing: Vec<_> = runs
        .iter()
        .filter(is_missing)
        .map(|run| &run.text)
        .collect();
    assert!(missing.is_empty(), "{missing:?}");
}

#[test]
fn an_entry_that_became_plain_text_in_an_unknown_change_loses_its_number() {
    let nodes = vec![numbered("one"), numbered("two")];
    let mut layout = lay_out_all(&document_of(nodes.clone()));
    let mut plain_first = nodes;
    plain_first[0].attributes = plain("one").attributes;
    let document = document_of(plain_first);
    layout.update(document, &Changes::unknown());
    finish(&mut layout);
    assert_eq!(labels(&layout), ["1."]);
}
