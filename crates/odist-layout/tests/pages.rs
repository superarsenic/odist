#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used)]

mod support;

use odist_core::edit::{self, is_followed_by_body};
use odist_core::style::ParagraphChanges;
use odist_core::{
    Document, Node, NodeKind, PageNumberFormat, PageNumberPosition, PageSetup, Position,
    RunningNames, RunningText, RunningTexts, Selection, StyleRef, StyleSheet, Transaction,
    attribute,
};
use odist_layout::{
    BreakLabels, Changes, DocumentLayout, LineArea, Movement, Overlays, PageCount, Paper, Sheet,
    layout_units,
};
use odist_scene::{Layer, LinePattern, Point, Rectangle};
use odist_text::synthetic_novel;
use support::*;

const MARGIN: f32 = 96.0;

fn setup(columns: u8) -> PageSetup {
    PageSetup {
        columns,
        ..PageSetup::default()
    }
}

fn in_pages(document: &Document, columns: u8) -> DocumentLayout {
    let mut layout = lay_out_on(document, Sheet::pages(&setup(columns)));
    finish(&mut layout);
    layout
}

fn lines_of(layout: &mut DocumentLayout) -> Vec<(Position, LineArea)> {
    let blocks: Vec<_> = layout.document().blocks().map(|node| node.id).collect();
    let mut lines = Vec::new();
    for id in blocks {
        let written = layout.paragraph(id).unwrap();
        for (index, line) in written.layout().lines().iter().enumerate() {
            let position = Position {
                node: id,
                offset: line.start,
            };
            lines.push((position, layout.line_area(id, index).unwrap()));
        }
    }
    lines
}

fn words(name: &str, times: usize) -> Node {
    let text =
        " several words that together fill more than one line of a narrow column on the page";
    plain(&format!("{name}{}", text.repeat(times)))
}

fn first_line(layout: &mut DocumentLayout, block: usize) -> LineArea {
    let id = layout.document().block_at(block).unwrap().id;
    layout.line_area(id, 0).unwrap()
}

fn page_of(layout: &mut DocumentLayout, block: usize) -> u32 {
    first_line(layout, block).page.unwrap()
}

fn apply(layout: &mut DocumentLayout, transaction: &Transaction) {
    let document = layout.document().apply(transaction).unwrap();
    layout.update(document, &Changes::of(transaction));
}

fn middle(area: Rectangle) -> f32 {
    area.y + area.height / 2.0
}

fn assert_hit(layout: &mut DocumentLayout, position: Position, area: Rectangle) {
    let point = Point {
        x: area.x + 1.0,
        y: middle(area),
    };
    assert_eq!(layout.hit_test(point), Some(position));
    let caret = layout.caret_rectangle(position).unwrap();
    assert!((middle(caret) - middle(area)).abs() < area.height / 2.0);
    assert!((caret.x - area.x).abs() < 0.01);
}

#[test]
fn columns_fill_top_to_bottom_then_left_to_right_then_the_next_page() {
    let document = chapter(2_500);
    for columns in [1, 2, 3] {
        let mut layout = in_pages(&document, columns);
        let lines = lines_of(&mut layout);
        let mut previous = (0, 0, f32::MIN);
        for (position, line) in &lines {
            let page = line.page.unwrap();
            let paper = layout.page_area(page).unwrap();
            assert!(line.area.y >= paper.y + MARGIN - 0.1);
            assert!(line.area.bottom() <= paper.bottom() - MARGIN + 0.6);
            assert!(line.area.x >= paper.x + MARGIN - 0.1);
            assert!(line.area.right() <= paper.right() - MARGIN + 0.1);
            let place = (page, line.column, line.area.y);
            assert!(place > previous);
            previous = place;
            assert_hit(&mut layout, *position, line.area);
        }
        for column in 0..columns {
            assert!(lines.iter().any(|line| line.1.column == column));
        }
        let count = layout.page_count().unwrap();
        assert_eq!(count.pages, previous.0 + 1);
        assert!(count.pages >= 2);
    }
}

#[test]
fn a_paragraph_split_between_pages_is_drawn_on_both() {
    let document = document_of(vec![plain(&synthetic_novel(1_500, 3).join(" "))]);
    let mut layout = in_pages(&document, 1);
    let lines = lines_of(&mut layout);
    let split = lines
        .iter()
        .position(|line| line.1.page == Some(1))
        .unwrap();
    layout.scroll_to(f64::from(lines[split].1.area.y) - 300.0);
    let frame = frame_with(&layout, caret_at(lines[split].0), 1.0);
    assert_eq!(frame.layer(Layer::Sheets).fills.len(), 4);
    let drawn = &frame.layer(Layer::Text).glyphs;
    let gap = drawn
        .windows(2)
        .map(|pair| pair[1].origin.y - pair[0].origin.y)
        .fold(0.0, f32::max);
    assert!(gap > 2.0 * MARGIN);
    let caret = frame.layer(Layer::Input).fills[0].area;
    assert!((caret.y - 320.0).abs() < 2.0);
}

#[test]
fn paragraphs_choose_their_own_columns_and_text_continues_below_them() {
    for (lead, body) in [(1, 2), (12, 7), (30, 40), (1, 40)] {
        let mut nodes = vec![plain("Title")];
        nodes.extend((0..lead).map(|_| words("lead", 1)));
        nodes.extend((0..body).map(|_| with(words("body", 2), attribute::COLUMNS, 2)));
        nodes.push(words("closing", 1));
        let document = document_of(nodes);
        let mut layout = in_pages(&document, 1);
        let full = first_line(&mut layout, 0).area.width;
        let narrow = first_line(&mut layout, lead + 1).area;
        assert!(narrow.width < full / 2.0);
        let lines = lines_of(&mut layout);
        for (index, (position, line)) in lines.iter().enumerate() {
            assert_hit(&mut layout, *position, line.area);
            let overlaps = |other: &(Position, LineArea)| {
                let (one, other) = (line.area, other.1.area);
                one.x < other.right() - 0.5
                    && other.x < one.right() - 0.5
                    && one.y < other.bottom() - 0.5
                    && other.y < one.bottom() - 0.5
            };
            assert!(!lines[index + 1..].iter().any(overlaps));
        }
        let closing = first_line(&mut layout, lead + body + 1);
        assert_eq!(closing.area.width, full);
        let last_page = lines
            .iter()
            .rev()
            .find(|line| line.1.area.width < full)
            .unwrap()
            .1
            .page;
        let bottom = |column| {
            let in_column = lines.iter().filter(|(_, line)| {
                line.area.width < full && line.page == last_page && line.column == column
            });
            in_column
                .map(|line| line.1.area.bottom())
                .fold(0.0, f32::max)
        };
        let on_last_page = lines
            .iter()
            .filter(|(_, line)| line.area.width < full && line.page == last_page);
        if on_last_page.count() > 3 {
            assert!(bottom(1) > 0.0);
            assert!((bottom(0) - bottom(1)).abs() <= 3.0 * narrow.height);
        }
        let is_below = closing.area.y >= bottom(0).max(bottom(1)) - 0.5;
        assert!(is_below || closing.page > last_page);
    }
}

#[test]
fn a_style_sets_the_columns_of_its_paragraphs() {
    let document = document_of(vec![
        plain("Title").styled(StyleRef::Title),
        words("body", 3),
    ]);
    let mut layout = in_pages(&document, 2);
    let width = |layout: &mut DocumentLayout, block| first_line(layout, block).area.width;
    let narrow = width(&mut layout, 1);
    assert_eq!(width(&mut layout, 0), narrow);
    let mut sheet = StyleSheet::default();
    sheet.change(|styles| {
        let spanning = ParagraphChanges {
            columns: Some(1),
            ..ParagraphChanges::default()
        };
        styles.paragraphs.set_changes(StyleRef::Title, spanning)
    });
    layout.set_styles(sheet.resolved().clone());
    assert!(width(&mut layout, 0) > 2.0 * narrow);
    assert_eq!(width(&mut layout, 1), narrow);
    let title = first_line(&mut layout, 0).area;
    assert!(first_line(&mut layout, 1).area.y >= title.bottom() - 1.0);
}

#[test]
fn a_paragraph_after_a_page_break_starts_at_the_top_of_the_next_page() {
    let nodes = ["one", "two", "three", "four"].map(plain).to_vec();
    let document = document_of(nodes);
    let mut layout = in_pages(&document, 1);
    let first = first_line(&mut layout, 0).area.y;
    let page = |layout: &DocumentLayout, page| layout.page_area(page).unwrap().y;
    let from_page = first - page(&layout, 0);
    let third = at(&document, 2, 0);
    let set_break = |layout: &mut DocumentLayout, kind: Option<&str>| {
        let value = kind.map(serde_json::Value::from);
        let caret = Selection::at(third);
        let change =
            edit::set_attribute(layout.document(), caret, attribute::BREAK, value.as_ref());
        apply(layout, &change);
    };
    set_break(&mut layout, Some("page"));
    assert_eq!(layout.page_count().unwrap().pages, 2);
    let pages: Vec<u32> = (0..4).map(|block| page_of(&mut layout, block)).collect();
    assert_eq!(pages, [0, 0, 1, 1]);
    let moved = first_line(&mut layout, 2).area.y - page(&layout, 1);
    assert_near(f64::from(moved), f64::from(from_page), 0.1);
    let second = first_line(&mut layout, 1).area;
    let below = Point {
        x: second.x,
        y: second.y + 200.0,
    };
    assert_eq!(
        layout.hit_test(below).unwrap().node,
        at(&document, 1, 0).node
    );

    set_break(&mut layout, Some("section"));
    assert_eq!(layout.page_count().unwrap().pages, 1);
    assert_eq!(frame(&layout).layer(Layer::HiddenBorders).lines.len(), 1);
    set_break(&mut layout, None);
    assert!(frame(&layout).layer(Layer::HiddenBorders).lines.is_empty());
}

#[test]
fn a_page_break_ends_columns_and_moves_a_whole_box() {
    let callout = with(Node::container(NodeKind::Callout), attribute::BREAK, "page");
    let nodes = vec![
        plain("one"),
        callout.clone(),
        plain("two").inside(callout.id),
        plain("three").inside(callout.id),
        plain("four"),
    ];
    let mut layout = in_pages(&document_of(nodes), 2);
    for (block, page) in [0, 1, 1, 1].into_iter().enumerate() {
        let line = first_line(&mut layout, block);
        assert_eq!((line.page, line.column), (Some(page), 0));
    }
    assert!(layout.box_areas(callout.id)[0].y > layout.page_area(1).unwrap().y);
}

#[test]
fn a_page_break_ends_columns_and_moves_a_whole_table() {
    let mut table = support::tables::table_nodes(
        None,
        support::tables::cells(&[&["two", "three"], &["four", "five"]]),
    );
    table[0] = with(table[0].clone(), attribute::BREAK, "page");
    let mut nodes = vec![plain("one")];
    nodes.extend(table);
    nodes.push(plain("six"));
    let mut layout = in_pages(&document_of(nodes), 2);
    for (block, page) in [0, 1, 1, 1, 1, 1].into_iter().enumerate() {
        let line = first_line(&mut layout, block);
        assert_eq!((line.page, line.column), (Some(page), 0));
    }
}

#[test]
fn without_pages_a_break_is_a_labelled_line_above_its_paragraph() {
    let nodes = |marked: Node| vec![plain("one"), marked, plain("three")];
    let mut usual = lay_out(&document_of(nodes(plain("two"))));
    let broken = with(plain("two"), attribute::BREAK, "page");
    let mut layout = lay_out(&document_of(nodes(broken)));
    let room = first_line(&mut layout, 1).area.y - first_line(&mut usual, 1).area.y;
    assert_eq!(room, 36.0);
    let frame = frame(&layout);
    let label: String = frame
        .layer(Layer::LineNumbers)
        .glyphs
        .iter()
        .map(|run| &*run.text)
        .collect();
    assert_eq!(label, "Page break");
    let rules = &frame.layer(Layer::HiddenBorders).lines;
    assert_eq!(rules.len(), 2);
    let text = first_line(&mut layout, 1).area.y + 20.0;
    for rule in rules {
        assert_eq!(rule.pattern, LinePattern::Dashed);
        assert!(rule.area.y < text && rule.area.y > text - 36.0);
    }
}

#[test]
fn the_first_paragraph_shows_no_break() {
    let nodes = vec![plain("one"), with(plain("two"), attribute::BREAK, "page")];
    let document = document_of(nodes);
    let first = at(&document, 0, 0);
    for sheet in [Sheet::endless(WIDTH), Sheet::pages(&setup(1))] {
        let mut layout = lay_out_on(&document, sheet);
        let start = first_line(&mut layout, 0).area.y;
        let removed = edit::remove_blocks(&document, Selection::at(first), first.node, first.node);
        apply(&mut layout, &removed);
        assert_eq!(first_line(&mut layout, 0).area.y, start);
        assert!(frame(&layout).layer(Layer::HiddenBorders).lines.is_empty());
    }
}

#[test]
fn a_style_can_start_every_paragraph_on_a_new_page() {
    let title = |text| plain(text).styled(StyleRef::Title);
    let nodes = vec![
        title("first"),
        plain("text"),
        title("second"),
        plain("text"),
    ];
    let mut layout = in_pages(&document_of(nodes), 1);
    assert_eq!(layout.page_count().unwrap().pages, 1);
    let mut sheet = StyleSheet::default();
    sheet.change(|styles| {
        let starting = ParagraphChanges {
            starts_page: Some(true),
            ..ParagraphChanges::default()
        };
        styles.paragraphs.set_changes(StyleRef::Title, starting)
    });
    layout.set_styles(sheet.resolved().clone());
    let pages: Vec<u32> = (0..4).map(|block| page_of(&mut layout, block)).collect();
    assert_eq!(pages, [0, 0, 1, 1]);
}

#[test]
fn a_paragraph_kept_with_the_next_one_moves_to_its_page() {
    let document = document_of((0..80).map(|_| plain("line")).collect());
    let mut layout = in_pages(&document, 1);
    let first = (0..80)
        .find(|&block| page_of(&mut layout, block) == 1)
        .unwrap();
    let caret = Selection::at(at(&document, first - 1, 0));
    let keep = edit::set_attribute(
        &document,
        caret,
        attribute::KEEP_WITH_NEXT,
        Some(&true.into()),
    );
    apply(&mut layout, &keep);
    let pages = [first - 2, first - 1, first].map(|block| page_of(&mut layout, block));
    assert_eq!(pages, [0, 1, 1]);
}

#[test]
fn a_heading_goes_to_the_next_page_with_its_text() {
    let lines = |count: usize, last: Vec<Node>| {
        let mut nodes: Vec<Node> = (0..count).map(|_| plain("One line")).collect();
        nodes.extend(last);
        document_of(nodes)
    };
    let filled = lines(80, Vec::new());
    let mut layout = in_pages(&filled, 1);
    let first = (0..80)
        .find(|&block| page_of(&mut layout, block) == 1)
        .unwrap();
    for level in 1..=6 {
        let heading = plain("Heading").styled(StyleRef::Heading(level));
        let document = lines(first - 1, vec![heading, plain("Text below")]);
        let mut layout = in_pages(&document, 1);
        let pages = [first - 2, first - 1, first].map(|block| page_of(&mut layout, block));
        assert_eq!(pages, [0, 1, 1]);
    }
}

#[test]
fn page_numbers_follow_the_chosen_position_format_and_first_page_rule() {
    let document = chapter(1_500);
    let mut layout = in_pages(&document, 1);
    let page = layout.page_area(0).unwrap();
    let number = layout.page_number_area(0).unwrap();
    assert!(number.y > page.bottom() - MARGIN && number.bottom() < page.bottom());
    let centre = |area: Rectangle| area.x + area.width / 2.0;
    assert!((centre(number) - centre(page)).abs() < 1.0);

    let top_right = PageSetup {
        page_number_position: PageNumberPosition::TopRight,
        page_number_format: PageNumberFormat::LowerRoman,
        number_first_page: false,
        ..setup(1)
    };
    let laid_out = layout.paragraphs_laid_out();
    layout.set_sheet(Sheet::pages(&top_right));
    assert_eq!(layout.paragraphs_laid_out(), laid_out);
    assert_eq!(layout.page_number_area(0), None);
    layout.scroll_by(900.0);
    let page = layout.page_area(1).unwrap();
    let number = layout.page_number_area(1).unwrap();
    assert!(number.y > page.y && number.bottom() < page.y + MARGIN);
    assert!((number.right() - (page.right() - MARGIN)).abs() < 1.0);
    let shown = |layout: &DocumentLayout| -> String {
        let frame = frame(layout);
        let runs = &frame.layer(Layer::PageNumbers).glyphs;
        runs.iter().map(|run| &*run.text).collect()
    };
    assert!(shown(&layout).starts_with("ii"));
    let later = Paper::new(&top_right).after_pages(4);
    layout.set_sheet(Sheet::Pages(later));
    assert!(shown(&layout).contains("vi"));
}

#[test]
fn zooming_in_page_view_lays_nothing_out_and_places_nothing_again() {
    let document = chapter(20_000);
    let mut layout = in_pages(&document, 1);
    layout.centre(at(&document, 100, 0));
    let first = layout.hit_test(Point { x: 0.0, y: 5.0 });
    let done = (layout.paragraphs_laid_out(), layout.items_placed());
    for zoom in [0.5, 1.1, 2.0] {
        let paper = Paper::new(&setup(1)).with_gap_between_pages(28.0 / zoom);
        layout.set_sheet(Sheet::Pages(paper));
        layout.set_view_height(VIEW / zoom);
        let frame = frame_with(&layout, Overlays::default(), zoom);
        assert!(!frame.layer(Layer::Text).glyphs.is_empty());
        assert_eq!(layout.hit_test(Point { x: 0.0, y: 5.0 }), first);
    }
    let now = (layout.paragraphs_laid_out(), layout.items_placed());
    assert_eq!(now, done);
}

#[test]
fn a_letter_places_one_paragraph_again_when_its_lines_stay() {
    let document = chapter(20_000);
    let mut layout = in_pages(&document, 1);
    let caret = Selection::at(at(&document, 2, 5));
    let lines = |layout: &mut DocumentLayout| {
        let written = layout.paragraph(caret.caret.node).unwrap();
        written.layout().lines().len()
    };
    let before = (lines(&mut layout), layout.items_placed());
    let typed = edit::insert_text(&document, caret, "i");
    apply(&mut layout, &typed);
    assert_eq!(lines(&mut layout), before.0);
    assert_eq!(layout.items_placed(), before.1 + 1);
}

#[test]
fn a_paragraph_more_places_only_the_items_before_the_next_page_break() {
    let mut nodes: Vec<Node> = (0..600).map(|_| words("text", 2)).collect();
    nodes[50] = with(nodes[50].clone(), attribute::BREAK, "page");
    let document = document_of(nodes);
    let mut layout = in_pages(&document, 1);
    let last = page_of(&mut layout, 599);
    let before = layout.items_placed();
    for _ in 0..40 {
        let caret = Selection::at(at(layout.document(), 2, 5));
        let enter = edit::break_paragraph(layout.document(), caret, &is_followed_by_body);
        apply(&mut layout, &enter);
    }
    let placed = layout.items_placed() - before;
    assert!((40..40 * 100).contains(&placed), "{placed}");
    assert!(page_of(&mut layout, 639) > last);
    let mut fresh = in_pages(&layout.document().clone(), 1);
    assert_eq!(lines_of(&mut layout).len(), lines_of(&mut fresh).len());
    assert_eq!(layout.page_count(), fresh.page_count());
}

#[test]
fn page_breaks_that_change_above_do_not_move_what_is_read() {
    for columns in [1, 2] {
        let document = chapter(20_000);
        let mut layout = in_pages(&document, columns);
        let far = at(&document, 90, 0);
        layout.centre(far);
        let seen = (0..40).find_map(|step| {
            let y = step as f32 * 10.0;
            let line = layout.hit_test(Point { x: 0.0, y })?;
            let is_seen = layout.caret_rectangle(line)?.bottom() > 0.0;
            is_seen.then_some(line)
        });
        let line = seen.unwrap();
        let y = |layout: &mut DocumentLayout| f64::from(layout.caret_rectangle(line).unwrap().y);
        let before = (y(&mut layout), layout.page_of(line));
        let above = at(&document, 3, 0);
        let long = "more words ".repeat(700);
        let typed = edit::insert_text(&document, Selection::at(above), &long);
        apply(&mut layout, &typed);
        assert_near(y(&mut layout), before.0, 0.02);
        assert!(layout.page_of(line) > before.1);
    }
}

#[test]
fn the_page_count_is_provisional_while_text_is_only_estimated() {
    let document = chapter(20_000);
    let mut layout = lay_out_on(&document, Sheet::pages(&setup(1)));
    let line = at(&document, 60, 0);
    layout.centre(line);
    let y = layout.caret_rectangle(line).unwrap().y;
    assert!(layout.page_count().unwrap().is_provisional);
    let pool = Waiting::default();
    layout.continue_in_background(&pool, &no_wake());
    pool.finish();
    let pages = layout.take_finished().pages.unwrap();
    assert!(!pages.is_provisional);
    let moved = layout.caret_rectangle(line).unwrap().y - y;
    assert!(moved.abs() < 0.05);
    let fresh = in_pages(&document, 1);
    assert_eq!(fresh.page_count(), Some(pages));
    assert_eq!(lay_out(&document).page_count(), None::<PageCount>);
}

#[test]
fn switching_between_pages_and_none_keeps_the_place() {
    let document = chapter(20_000);
    let mut layout = lay_out_all(&document);
    let line = at(&document, 60, 0);
    layout.centre(line);
    let y = |layout: &mut DocumentLayout| layout.caret_rectangle(line).unwrap().y;
    let before = y(&mut layout);
    layout.set_sheet(Sheet::pages(&setup(2)));
    assert!((y(&mut layout) - before).abs() < VIEW);
    layout.set_sheet(Sheet::endless(WIDTH));
    assert!((y(&mut layout) - before).abs() < VIEW);
    finish(&mut layout);
    let fresh = lay_out_all(&document);
    assert_near(layout.content_height(), fresh.content_height(), 0.01);
}

#[test]
fn up_and_down_keep_the_place_in_the_line_between_columns() {
    let document = chapter(3_000);
    let mut layout = in_pages(&document, 2);
    let lines = lines_of(&mut layout);
    let second = lines.iter().position(|line| line.1.column == 1).unwrap();
    let from = layout
        .hit_test(Point {
            x: lines[second].1.area.x + 80.0,
            y: middle(lines[second].1.area),
        })
        .unwrap();
    let x = layout.caret_x(from).unwrap();
    assert!((x - 80.0).abs() < 10.0);
    let up = layout.moved(from, Movement::Up, Some(x));
    let caret = layout.caret_rectangle(up).unwrap();
    assert!((middle(caret) - middle(lines[second - 1].1.area)).abs() < 2.0);
    assert!((caret.x - x).abs() < 20.0);
    assert_eq!(layout.moved(up, Movement::Down, Some(x)), from);
    let next_page = layout.moved(from, Movement::PageDown, Some(x));
    assert!(layout.caret_rectangle(next_page).unwrap().x > lines[second].1.area.x);
}

#[test]
fn a_page_has_the_size_and_margins_of_its_setup() {
    let landscape = PageSetup {
        landscape: true,
        ..setup(1)
    };
    let mut layout = lay_out_on(&chapter(300), Sheet::pages(&landscape));
    let page = layout.page_area(0).unwrap();
    let millimetres = |length: f64| layout_units(length / 25.4 * 72.0);
    assert!((page.width - millimetres(297.0)).abs() < 0.01);
    assert!((page.height - millimetres(210.0)).abs() < 0.01);
    assert_eq!(page.y, 28.0);
    let line = first_line(&mut layout, 0).area;
    assert!((line.x - page.x - MARGIN).abs() < 0.01);
    assert_eq!(layout.page_area(500), None);
}

#[test]
fn a_page_break_is_marked_just_above_the_text_of_its_page() {
    let label = |layout: &DocumentLayout| -> String {
        let frame = frame(layout);
        let runs = &frame.layer(Layer::LineNumbers).glyphs;
        runs.iter().map(|run| &*run.text).collect()
    };
    for (kind, expected) in [
        ("page", "Page break"),
        ("page-section", "Section break, new page"),
        ("section", ""),
    ] {
        let broken = with(plain("two"), attribute::BREAK, kind);
        let mut layout = in_pages(&document_of(vec![plain("one"), broken]), 1);
        let page = page_of(&mut layout, 1);
        assert_eq!(page, u32::from(kind != "section"));
        layout.scroll_to(f64::from(page) * 1000.0);
        assert_eq!(label(&layout), expected);
        let text = first_line(&mut layout, 1).area.y + 20.0;
        let frame = frame(&layout);
        let rules = &frame.layer(Layer::HiddenBorders).lines;
        assert_eq!(rules.len(), if expected.is_empty() { 1 } else { 2 });
        for rule in rules {
            let middle = middle(rule.area);
            assert!(middle <= text + 1.0 && middle > text - 12.0, "{kind}");
        }
    }
    let broken = with(plain("two"), attribute::BREAK, "page");
    let mut layout = in_pages(&document_of(vec![plain("one"), broken]), 1);
    layout.scroll_to(1000.0);
    layout.set_break_labels(BreakLabels {
        page: "Sivunvaihto".into(),
        ..BreakLabels::default()
    });
    assert_eq!(label(&layout), "Sivunvaihto");
}

#[test]
fn a_point_between_columns_belongs_to_the_nearer_one() {
    let mut layout = in_pages(&chapter(3_000), 2);
    let lines = lines_of(&mut layout);
    let of = |column| lines.iter().find(|line| line.1.column == column).unwrap();
    let (left, right) = (of(0).1.area, of(1).1.area);
    let gap = right.x - left.right();
    assert!(gap > 10.0);
    let column_at = |layout: &mut DocumentLayout, x| {
        let hit = layout.hit_test(Point { x, y: middle(left) }).unwrap();
        layout.caret_rectangle(hit).unwrap().x > right.x - gap / 2.0
    };
    assert!(!column_at(&mut layout, left.right() + gap * 0.4));
    assert!(column_at(&mut layout, left.right() + gap * 0.6));
}

#[test]
fn many_boxes_changed_at_once_equal_a_new_layout() {
    let mut nodes = Vec::new();
    let mut longer = Vec::new();
    for _ in 0..30 {
        let callout = Node::container(NodeKind::Callout);
        let first = plain("first").inside(callout.id);
        let second = plain("second").inside(callout.id);
        nodes.extend([callout.clone(), first.clone()]);
        longer.extend([callout, first, second]);
    }
    let sheet = Sheet::pages(&PageSetup::default());
    let mut layout = lay_out_on(&document_of(nodes), sheet.clone());
    finish(&mut layout);
    let document = document_of(longer);
    layout.update(document.clone(), &Changes::unknown());
    finish(&mut layout);
    let mut fresh = lay_out_on(&document, sheet);
    finish(&mut fresh);
    assert_eq!(layout.page_count(), fresh.page_count());
    assert_eq!(frame(&layout), frame(&fresh));
    for (index, node) in document
        .blocks()
        .enumerate()
        .filter(|(index, _)| index % 2 == 1)
    {
        let above = layout.caret_rectangle(at(&document, index - 1, 0)).unwrap();
        let caret = layout.caret_rectangle(Position::new(node.id, 0)).unwrap();
        assert!(caret.y > above.y, "box {}", index / 2);
    }
}

#[test]
fn headers_and_footers_show_the_names_beside_the_page_number() {
    let mut texts = RunningTexts::default();
    texts.put(PageNumberPosition::TopLeft, RunningText::Project);
    texts.put(PageNumberPosition::TopRight, RunningText::Chapter);
    let mut setup = PageSetup {
        page_number_position: PageNumberPosition::TopRight,
        left_running_texts: texts.mirrored(),
        running_texts: texts,
        ..setup(1)
    };
    let mut layout = in_pages(&chapter(1_500), 1);
    let names = |chapter: &str| RunningNames {
        project: "Storm".into(),
        chapter: chapter.into(),
    };
    let shown = |layout: &mut DocumentLayout, page: u32| -> String {
        let area = layout.page_area(page).unwrap();
        layout.scroll_by(area.y.into());
        let frame = frame(layout);
        let area = layout.page_area(page).unwrap();
        let runs = frame.layer(Layer::PageNumbers).glyphs.iter();
        let on_page = runs.filter(|run| {
            run.origin.y > ORIGIN.y + area.y && run.origin.y < ORIGIN.y + area.bottom()
        });
        on_page
            .map(|run| run.text.to_string())
            .collect::<Vec<_>>()
            .join("|")
    };
    layout.set_sheet(Sheet::pages(&setup));
    layout.set_running_names(names("One"));
    assert_eq!(shown(&mut layout, 0), "1");
    assert_eq!(shown(&mut layout, 1), "Storm|One\u{2003}2");
    setup.left_pages_differ = true;
    setup.running_text_on_first_page = true;
    layout.set_sheet(Sheet::pages(&setup));
    assert_eq!(shown(&mut layout, 1), "2\u{2003}One|Storm");
    let page = layout.page_area(1).unwrap();
    let left = layout
        .running_text_area(1, PageNumberPosition::TopLeft)
        .unwrap();
    let right = layout
        .running_text_area(1, PageNumberPosition::TopRight)
        .unwrap();
    assert!((left.x - (page.x + MARGIN)).abs() < 1.0);
    assert!((right.right() - (page.right() - MARGIN)).abs() < 1.0);
    assert_eq!(shown(&mut layout, 0), "Storm|One\u{2003}1");
    layout.set_running_names(names(&"A very long name ".repeat(12)));
    let long = shown(&mut layout, 0);
    assert!(long.starts_with("Storm|A very long name") && long.ends_with("…\u{2003}1"));
    let place = |place| layout.running_text_area(0, place).unwrap();
    let (left, right) = (
        place(PageNumberPosition::TopLeft),
        place(PageNumberPosition::TopRight),
    );
    assert!(left.right() < right.x && right.width > page.width / 4.0);
}
