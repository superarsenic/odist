#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used)]

mod support;

use odist_core::edit::{self, is_followed_by_body};
use odist_core::style::{CharacterChanges, ParagraphChanges};
use odist_core::{
    CharOffset, CharacterStyleRef, ColorChoice, Document, Id, LINE_BREAK, Look, Marks, NamedColor,
    Node, NodeKind, Position, Selection, StyleRef, StyleSheet, Text, Transaction, attribute,
};
use odist_layout::{
    Caret, CaretShape, Changes, Composition, DocumentLayout, Movement, Overlays, Sheet,
    layout_units,
};
use odist_scene::{Layer, LinePattern, Point};
use odist_text::BUNDLED_FIXED_WIDTH;
use std::time::Duration;
use support::*;

fn apply(layout: &mut DocumentLayout, transaction: &Transaction) {
    let document = layout.document().apply(transaction).unwrap();
    layout.update(document, &Changes::of(transaction));
}

fn type_at(layout: &mut DocumentLayout, position: Position, text: &str) {
    let transaction = edit::insert_text(layout.document(), Selection::at(position), text);
    apply(layout, &transaction);
}

fn shown_text(layout: &DocumentLayout) -> String {
    frame(layout)
        .layer(Layer::Text)
        .glyphs
        .iter()
        .map(|run| &*run.text)
        .collect()
}

fn text_position(layout: &mut DocumentLayout, position: Position) -> f64 {
    f64::from(layout.caret_rectangle(position).unwrap().y)
}

#[test]
fn a_chapter_is_drawn_from_the_top_with_only_what_is_visible_laid_out() {
    let document = chapter(20_000);
    let layout = lay_out(&document);
    assert!(layout.paragraphs_laid_out() < 20);
    assert!(!layout.is_finished());
    let frame = frame(&layout);
    let runs = &frame.layer(Layer::Text).glyphs;
    assert!(runs.len() > 10);
    let first = document.block_at(0).unwrap().text().unwrap().as_str();
    assert!(shown_text(&layout).starts_with(&first[..30]));
    assert!(runs[0].origin.y > TOP_MARGIN + 20.0);
    assert_eq!(runs[0].origin.x, 100.0);
    assert!(runs.iter().all(|run| run.origin.y < VIEW + 60.0));
}

#[test]
fn an_empty_document_and_an_empty_paragraph_can_be_shown() {
    let mut empty = lay_out(&Document::empty(Id::generate()));
    assert!(shown_text(&empty).is_empty());
    assert_eq!(empty.hit_test(Point { x: 5.0, y: 5.0 }), None);
    let document = Document::with_one_paragraph(Id::generate());
    let mut layout = lay_out(&document);
    let caret = layout.caret_rectangle(at(&document, 0, 0)).unwrap();
    assert!(caret.height > 10.0);
    let hit = layout.hit_test(Point { x: 50.0, y: 500.0 });
    assert_eq!(hit, Some(at(&document, 0, 0)));
}

#[test]
fn every_visible_caret_position_is_hit_where_it_is_drawn() {
    let document = chapter(2_000);
    let mut layout = lay_out(&document);
    layout.scroll_by(333.0);
    let mut hits = 0;
    for block in 0..document.block_count() {
        let length = document.block_at(block).unwrap().text_length();
        for offset in (0..=length).step_by(7) {
            let position = at(&document, block, offset);
            let caret = layout.caret_rectangle(position).unwrap();
            if caret.y < 0.0 || caret.bottom() > VIEW {
                continue;
            }
            let point = Point {
                x: caret.x,
                y: caret.y + caret.height / 2.0,
            };
            assert_eq!(layout.hit_test(point), Some(position));
            hits += 1;
        }
    }
    assert!(hits > 50);
}

#[test]
fn a_letter_lays_out_its_paragraph_only() {
    let document = chapter(20_000);
    let mut layout = lay_out_all(&document);
    let before = layout.paragraphs_laid_out();
    type_at(&mut layout, at(&document, 2, 5), "x");
    assert_eq!(layout.paragraphs_laid_out(), before + 1);
    assert!(layout.is_finished());
}

#[test]
fn enter_lays_out_two_paragraphs() {
    let document = chapter(20_000);
    let mut layout = lay_out_all(&document);
    let before = layout.paragraphs_laid_out();
    let caret = Selection::at(at(&document, 2, 5));
    let enter = edit::break_paragraph(&document, caret, &is_followed_by_body);
    apply(&mut layout, &enter);
    assert_eq!(layout.paragraphs_laid_out(), before + 2);
    assert!(layout.is_finished());
}

#[test]
fn overlays_scrolling_and_frames_lay_out_nothing_that_is_ready() {
    let document = chapter(5_000);
    let mut layout = lay_out_all(&document);
    let before = layout.paragraphs_laid_out();
    let selection = Selection {
        anchor: at(&document, 1, 3),
        caret: at(&document, 4, 9),
    };
    let matches = |_: Id| vec![CharOffset(0)..CharOffset(4)];
    for step in 0..30 {
        layout.scroll_by(f64::from(step) * 13.0);
        let overlays = Overlays {
            selection: Some(selection),
            matches: Some(&matches),
            ..caret_at(selection.caret)
        };
        frame_with(&layout, overlays, 1.5);
    }
    assert_eq!(layout.paragraphs_laid_out(), before);
}

#[test]
fn replacing_estimates_above_the_view_does_not_move_what_is_read() {
    let document = chapter(40_000);
    let pool = Waiting::default();
    let mut layout = lay_out(&document);
    let middle = at(&document, document.block_count() / 2, 40);
    layout.centre(middle);
    let seen = shown_text(&layout);
    let (caret, top) = (text_position(&mut layout, middle), layout.top());
    assert_near(caret, f64::from(VIEW) / 2.0 - 14.0, 15.0);
    layout.continue_in_background(&pool, &no_wake());
    pool.finish();
    let progress = layout.take_finished();
    assert!(progress.changed && progress.finished);
    assert!((layout.top() - top).abs() > 1.0);
    assert_near(text_position(&mut layout, middle), caret, 0.01);
    assert_eq!(shown_text(&layout), seen);
}

#[test]
fn scrolling_up_into_unmeasured_text_moves_by_the_wanted_distance() {
    let document = chapter(40_000);
    let mut layout = lay_out(&document);
    let middle = at(&document, document.block_count() / 2, 0);
    layout.centre(middle);
    let mut expected = text_position(&mut layout, middle);
    for _ in 0..40 {
        layout.scroll_by(-37.5);
        expected += 37.5;
        assert_near(text_position(&mut layout, middle), expected, 0.05);
    }
}

#[test]
fn edits_above_the_view_do_not_move_what_is_read() {
    let document = chapter(20_000);
    let mut layout = lay_out_all(&document);
    let far = at(&document, 80, 0);
    layout.reveal(far, 0.0, 0.0);
    let caret = text_position(&mut layout, far);
    let above = at(&document, 3, 10);
    type_at(&mut layout, above, &"more words ".repeat(60));
    assert_near(text_position(&mut layout, far), caret, 0.01);
    let first = at(&document, 0, 0).node;
    let removed = edit::remove_blocks(
        layout.document(),
        Selection::at(far),
        first,
        at(&document, 20, 0).node,
    );
    apply(&mut layout, &removed);
    assert_near(text_position(&mut layout, far), caret, 0.01);
}

#[test]
fn removing_everything_in_view_shows_what_is_left() {
    let document = chapter(5_000);
    let mut layout = lay_out_all(&document);
    let last = document.block_count() - 1;
    layout.reveal(at(&document, last, 0), 0.0, 0.0);
    let selection = Selection {
        anchor: at(&document, 2, 0),
        caret: at(&document, last, 1),
    };
    let deleted = edit::delete_selection(&document, selection);
    apply(&mut layout, &deleted);
    assert!(layout.top() <= layout.content_height());
    assert!(!shown_text(&layout).is_empty());
}

#[test]
fn a_new_width_keeps_the_line_that_was_at_the_top() {
    let text = "Every word of this long paragraph counts. ".repeat(300);
    let document = document_of(vec![plain("Start."), plain(&text), plain("End.")]);
    let mut layout = lay_out_all(&document);
    let place = at(&document, 1, 6_000);
    layout.reveal(place, 0.0, 0.0);
    let distance = text_position(&mut layout, place);
    layout.scroll_by(distance);
    let first = layout.hit_test(Point { x: 0.0, y: 5.0 }).unwrap();
    layout.set_sheet(Sheet::endless(410.0));
    assert!(text_position(&mut layout, first).abs() < 30.0);
}

#[test]
fn results_for_text_that_has_changed_since_are_dropped() {
    let document = chapter(10_000);
    let pool = Waiting::default();
    let mut layout = lay_out(&document);
    layout.continue_in_background(&pool, &no_wake());
    let many = Selection {
        anchor: at(&document, 40, 0),
        caret: at(&document, 80, 1),
    };
    let bold = edit::toggle_look(&document, many, Look::BOLD);
    apply(&mut layout, &bold);
    pool.finish();
    assert!(!layout.take_finished().finished);
    finish(&mut layout);
    let fresh = lay_out_all(layout.document());
    assert_near(layout.content_height(), fresh.content_height(), 0.01);
    layout.continue_in_background(&pool, &no_wake());
    layout.set_sheet(Sheet::endless(300.0));
    pool.finish();
    assert!(!layout.take_finished().changed);
}

#[test]
fn work_in_short_steps_goes_on_until_everything_is_laid_out() {
    let document = chapter(40_000);
    let pool = Waiting::default();
    let mut layout = lay_out(&document);
    layout.work_in_steps_of(Some(Duration::ZERO));
    let mut frames = 0;
    while !layout.is_finished() {
        layout.continue_in_background(&pool, &no_wake());
        assert_eq!(pool.len(), 1);
        pool.finish();
        assert!(layout.take_finished().changed);
        frames += 1;
    }
    assert!(frames > 10);
    let whole = lay_out_all(&document);
    assert_near(layout.content_height(), whole.content_height(), 0.01);
}

#[test]
fn a_short_step_takes_over_one_job_and_leaves_the_others_for_the_next() {
    let document = chapter(40_000);
    let pool = Waiting::default();
    let mut layout = lay_out(&document);
    layout.continue_in_background(&pool, &no_wake());
    let jobs = pool.len();
    assert!(jobs > 10);
    pool.finish();
    layout.work_in_steps_of(Some(Duration::ZERO));
    for _ in 1..jobs {
        assert!(!layout.take_finished().finished);
    }
    assert!(layout.take_finished().finished);
}

#[test]
fn paragraphs_are_searched_for_work_only_after_a_change() {
    let document = chapter(40_000);
    let pool = Waiting::default();
    let mut layout = lay_out(&document);
    layout.work_in_steps_of(Some(Duration::ZERO));
    for _ in 0..5 {
        layout.continue_in_background(&pool, &no_wake());
        pool.finish();
        layout.take_finished();
    }
    assert_eq!(layout.searches_for_work(), 1);
    layout.set_sheet(Sheet::endless(300.0));
    layout.continue_in_background(&pool, &no_wake());
    assert_eq!(layout.searches_for_work(), 2);
}

#[test]
fn a_paragraph_composed_in_during_background_work_is_laid_out_afterwards() {
    let document = chapter(40_000);
    let pool = Waiting::default();
    let mut layout = lay_out(&document);
    layout.continue_in_background(&pool, &no_wake());
    let far = at(&document, document.block_count() - 1, 0);
    layout.set_composition(Some(Composition {
        position: far,
        text: "new".into(),
        caret: 0,
    }));
    pool.finish();
    assert!(!layout.take_finished().finished);
    layout.continue_in_background(&pool, &no_wake());
    layout.set_composition(None);
    finish(&mut layout);
}

#[test]
fn rejected_results_ask_for_another_frame_that_orders_them_again() {
    let document = document_of((0..200).map(|_| plain("some words")).collect());
    let pool = Waiting::default();
    let mut layout = lay_out(&document);
    layout.continue_in_background(&pool, &no_wake());
    let last = document.block_count() - 1;
    let everything = Selection {
        anchor: at(&document, 0, 0),
        caret: at(&document, last, 1),
    };
    let bold = edit::toggle_look(&document, everything, Look::BOLD);
    apply(&mut layout, &bold);
    layout.continue_in_background(&pool, &no_wake());
    pool.finish();
    let progress = layout.take_finished();
    assert!(progress.changed && !progress.finished);
    finish(&mut layout);
}

#[test]
fn work_that_waits_asks_for_another_frame_when_nothing_was_ready() {
    let document = chapter(40_000);
    let pool = Waiting::default();
    let mut layout = lay_out(&document);
    layout.work_in_steps_of(Some(Duration::ZERO));
    layout.continue_in_background(&pool, &no_wake());
    assert!(layout.take_finished().changed);
}

#[test]
fn a_zoom_step_lays_out_the_visible_part_first() {
    let document = chapter(20_000);
    let mut layout = lay_out_all(&document);
    let before = layout.paragraphs_laid_out();
    layout.set_sheet(Sheet::endless(WIDTH / 1.1));
    assert!(layout.paragraphs_laid_out() - before < 25);
    assert!(!layout.is_finished());
    finish(&mut layout);
}

#[test]
fn styles_decide_size_spacing_and_indent() {
    let nodes = vec![
        plain("Body"),
        plain("Heading").styled(StyleRef::Heading(1)),
        plain("Quote").styled(StyleRef::Quote),
    ];
    let document = document_of(nodes);
    let layout = lay_out(&document);
    let frame = frame(&layout);
    let runs = &frame.layer(Layer::Text).glyphs;
    let shown: Vec<(&str, f32, f32)> = runs
        .iter()
        .map(|run| (&*run.text, run.size, run.origin.x))
        .collect();
    let expected = [
        ("Body", 16.0, 100.0),
        ("Heading", layout_units(12.0 * 32.0 / 18.0), 100.0),
        ("Quote", 16.0, 132.0),
    ];
    assert_eq!(shown, expected);
    assert!(runs[1].origin.y - runs[0].origin.y > 24.0 + 28.0);
}

#[test]
fn a_changed_style_sheet_changes_every_paragraph() {
    let document = chapter(2_000);
    let mut layout = lay_out_all(&document);
    let before = layout.content_height();
    let mut sheet = StyleSheet::default();
    sheet.change(|styles| {
        let larger = ParagraphChanges {
            font_size: Some(18.0),
            ..ParagraphChanges::default()
        };
        assert!(styles.paragraphs.set_changes(StyleRef::Body, larger));
    });
    layout.set_styles(sheet.resolved().clone());
    finish(&mut layout);
    assert!(layout.content_height() > before * 1.5);
    let laid_out = layout.paragraphs_laid_out();
    layout.set_styles(sheet.resolved().clone());
    assert_eq!(layout.paragraphs_laid_out(), laid_out);
    assert!(layout.is_finished());
}

#[test]
fn a_paragraphs_own_format_comes_before_its_style() {
    let with = |name, value: serde_json::Value| {
        let mut node = plain("Some words");
        node.attributes = node.attributes.with(name, Some(value));
        node
    };
    let document = document_of(vec![
        plain("Some words"),
        with(attribute::INDENT_START, 30.0.into()),
        with(attribute::SPACE_BEFORE, 60.0.into()),
    ]);
    let mut layout = lay_out(&document);
    let mut caret = |block| layout.caret_rectangle(at(&document, block, 0)).unwrap();
    let (first, second, third) = (caret(0), caret(1), caret(2));
    assert_eq!((first.x, second.x, third.x), (0.0, 40.0, 0.0));
    let usual = second.y - first.y;
    assert_near(f64::from(third.y - second.y), f64::from(usual + 80.0), 0.01);
}

#[test]
fn a_character_style_gives_font_size_colour_and_letter_spacing() {
    let mut sheet = StyleSheet::default();
    let style = CharacterStyleRef::Code;
    sheet.change(|styles| {
        let changes = CharacterChanges {
            size_tenths: Some(Some(240)),
            color: Some(Some(ColorChoice::Named(NamedColor::Red))),
            letter_spacing: Some(3.0),
            ..CharacterChanges::default()
        };
        assert!(styles.characters.set_changes(style, changes));
    });
    let marked = |marks| Node::paragraph(Text::marked("code", marks));
    let nodes = vec![
        marked(Marks {
            style: Some(style),
            ..Marks::default()
        }),
        marked(Marks {
            font: Some(BUNDLED_FIXED_WIDTH.into()),
            size_tenths: Some(240),
            ..Marks::default()
        }),
    ];
    let document = document_of(nodes);
    let mut layout = lay_out(&document);
    layout.set_styles(sheet.resolved().clone());
    let end = |layout: &mut DocumentLayout, block| layout.caret_x(at(&document, block, 4)).unwrap();
    let spaced = end(&mut layout, 0) - end(&mut layout, 1);
    assert_near(f64::from(spaced), 4.0 * 4.0, 0.05);
    let frame = frame(&layout);
    let runs = &frame.layer(Layer::Text).glyphs;
    assert_eq!((runs[0].size, runs[1].size), (32.0, 32.0));
    assert_eq!(runs[0].font.key, runs[1].font.key);
    assert_ne!(runs[0].color, PALETTE.text);
}

#[test]
fn a_point_is_a_72nd_and_a_layout_unit_a_96th_of_an_inch() {
    assert_eq!(layout_units(72.0), 96.0);
    assert_eq!(layout_units(12.0), 16.0);
}

#[test]
fn containers_hold_their_blocks_one_below_the_other() {
    let outer = Node::container(NodeKind::Callout);
    let inner = Node::container(NodeKind::Unknown("acme/box".into())).inside(outer.id);
    let nodes = vec![
        plain("one"),
        outer.clone(),
        plain("two").inside(outer.id),
        inner.clone(),
        plain("three").inside(inner.id),
        plain("four"),
    ];
    let document = document_of(nodes);
    let mut layout = lay_out_all(&document);
    let tops: Vec<f64> = (0..4)
        .map(|block| text_position(&mut layout, at(&document, block, 0)))
        .collect();
    assert!(tops.windows(2).all(|pair| pair[1] - pair[0] > 20.0));
    for (block, top) in tops.iter().enumerate() {
        let point = Point {
            x: 0.0,
            y: *top as f32 + 3.0,
        };
        assert_eq!(layout.hit_test(point), Some(at(&document, block, 0)));
    }
    type_at(&mut layout, at(&document, 2, 0), &"longer text ".repeat(40));
    let grown = text_position(&mut layout, at(&document, 3, 0));
    assert!(grown > tops[3] + 50.0);
    assert_near(
        text_position(&mut layout, at(&document, 2, 0)),
        tops[2],
        0.01,
    );
}

#[test]
fn marks_become_fonts_colours_and_lines() {
    let bold = Marks::of(Look::BOLD);
    let link = Marks {
        link: Some("https://example.org".into()),
        ..Marks::default()
    };
    let highlighted = Marks {
        highlight: Some(ColorChoice::Named(NamedColor::Yellow)),
        ..Marks::default()
    };
    let text = Text::marked("bold", bold)
        .joined(&Text::marked("link", link))
        .joined(&Text::marked("bright", highlighted));
    let document = document_of(vec![Node::paragraph(text)]);
    let frame = frame(&lay_out(&document));
    let runs = &frame.layer(Layer::Text).glyphs;
    assert_eq!(runs.len(), 3);
    assert_ne!(runs[0].font.key, runs[1].font.key);
    assert_ne!(runs[1].color, PALETTE.text);
    assert_eq!(frame.layer(Layer::Underlines).fills.len(), 1);
    let highlight = &frame.layer(Layer::Highlights).fills[0];
    assert!((highlight.area.x - runs[2].origin.x).abs() <= 0.5);
}

#[test]
fn a_selection_covers_the_paragraphs_between_its_ends() {
    let document = document_of(vec![plain("first"), plain("second"), plain("third")]);
    let layout = lay_out(&document);
    let selection = Selection {
        anchor: at(&document, 2, 3),
        caret: at(&document, 0, 2),
    };
    let areas = layout.selection_rectangles(selection);
    assert_eq!(areas.len(), 3);
    assert!(areas[0].x > 10.0);
    assert_eq!((areas[0].right(), areas[1].x), (WIDTH, 0.0));
    assert_eq!(areas[1].width, WIDTH);
    assert!(areas[2].width < 100.0);
    let overlays = Overlays {
        selection: Some(selection),
        ..Overlays::default()
    };
    let frame = frame_with(&layout, overlays, 1.0);
    assert_eq!(frame.layer(Layer::Selection).fills.len(), 3);
    let empty = layout.selection_rectangles(Selection::at(selection.caret));
    assert!(empty.is_empty());
}

#[test]
fn matches_are_marked_except_the_selected_one() {
    let document = document_of(vec![plain("sea and sea")]);
    let layout = lay_out(&document);
    let matches = |_: Id| vec![CharOffset(0)..CharOffset(3), CharOffset(8)..CharOffset(11)];
    let colors = |selection| {
        let overlays = Overlays {
            selection,
            matches: Some(&matches),
            ..Overlays::default()
        };
        let frame = frame_with(&layout, overlays, 1.0);
        let fills = &frame.layer(Layer::Selection).fills;
        fills.iter().map(|fill| fill.color).collect::<Vec<_>>()
    };
    assert_eq!(colors(None), [PALETTE.matches; 2]);
    let selection = Selection {
        anchor: at(&document, 0, 0),
        caret: at(&document, 0, 3),
    };
    assert_eq!(
        colors(Some(selection)),
        [PALETTE.matches, PALETTE.selection]
    );
}

#[test]
fn unknown_words_get_a_wavy_line_below_them() {
    let document = document_of(vec![plain("teh sea and teh land")]);
    let layout = lay_out(&document);
    let unknown = |_: Id| vec![CharOffset(0)..CharOffset(3), CharOffset(12)..CharOffset(15)];
    let overlays = Overlays {
        unknown_words: Some(&unknown),
        ..Overlays::default()
    };
    let frame = frame_with(&layout, overlays, 1.0);
    let lines = &frame.layer(Layer::Input).lines;
    assert_eq!(lines.len(), 2);
    assert!(lines[0].area.right() < lines[1].area.x);
    for line in lines {
        assert_eq!(line.pattern, LinePattern::Wavy);
        assert_eq!(line.color, PALETTE.unknown_words);
        assert!(line.area.width > line.area.height);
    }
    let without = frame_with(&layout, Overlays::default(), 1.0);
    assert!(without.layer(Layer::Input).lines.is_empty());
}

#[test]
fn text_being_composed_is_shown_but_not_part_of_the_document() {
    let document = document_of(vec![plain("before after")]);
    let mut layout = lay_out(&document);
    let position = at(&document, 0, 7);
    let plain_caret = layout.caret_rectangle(position).unwrap();
    layout.set_composition(Some(Composition {
        position,
        text: "にほん ".into(),
        caret: 2,
    }));
    assert_eq!(shown_text(&layout), "before にほん after");
    let caret = layout.caret_rectangle(position).unwrap();
    assert!(caret.x > plain_caret.x + 5.0);
    let end = layout.caret_rectangle(at(&document, 0, 12)).unwrap();
    let hit = layout.hit_test(Point {
        x: end.x + 50.0,
        y: end.y + 5.0,
    });
    assert_eq!(hit, Some(at(&document, 0, 12)));
    let hit = layout.hit_test(Point {
        x: caret.x,
        y: caret.y + 5.0,
    });
    assert_eq!(hit, Some(position));
    let frame = frame_with(&layout, caret_at(position), 1.0);
    assert_eq!(frame.layer(Layer::Input).fills.len(), 2);
    layout.set_composition(None);
    assert_eq!(shown_text(&layout), "before after");
    assert_eq!(layout.caret_rectangle(position), Some(plain_caret));
}

#[test]
fn the_caret_is_a_bar_or_covers_the_character() {
    let document = document_of(vec![plain("wide"), plain("")]);
    let layout = lay_out(&document);
    let width = |block, offset, shape| {
        let overlays = Overlays {
            caret: Some(Caret {
                position: at(&document, block, offset),
                shape,
                thickness: 2.0,
            }),
            ..Overlays::default()
        };
        let frame = frame_with(&layout, overlays, 1.0);
        frame.layer(Layer::Input).fills[0].area.width
    };
    assert_eq!(width(0, 0, CaretShape::Bar), 2.0);
    let (wide, narrow) = (
        width(0, 0, CaretShape::Block),
        width(0, 1, CaretShape::Block),
    );
    assert!(wide > narrow && narrow > 2.0);
    for (block, offset) in [(0, 4), (1, 0)] {
        assert!(width(block, offset, CaretShape::Block) > 10.0);
    }
}

#[test]
fn the_caret_has_the_chosen_thickness_and_never_disappears() {
    let document = document_of(vec![plain("wide")]);
    let layout = lay_out(&document);
    let drawn = |shape, thickness, scale| {
        let overlays = Overlays {
            caret: Some(Caret {
                position: at(&document, 0, 0),
                shape,
                thickness,
            }),
            ..Overlays::default()
        };
        let frame = frame_with(&layout, overlays, scale);
        frame.layer(Layer::Input).fills[0].area
    };
    let block = drawn(CaretShape::Block, 1.0, 1.0);
    let line = drawn(CaretShape::Underline, 4.0, 1.0);
    assert_eq!((line.x, line.width), (block.x, block.width));
    assert_eq!((line.bottom(), line.height), (block.bottom(), 4.0));
    assert_eq!(drawn(CaretShape::Bar, 4.0, 1.0).width, 4.0);
    for scale in [0.25, 0.33, 0.67, 1.0, 1.1, 2.0] {
        let one_pixel = 0.99 / scale;
        assert!(drawn(CaretShape::Bar, 1.0, scale).width >= one_pixel);
        assert!(drawn(CaretShape::Underline, 1.0, scale).height >= one_pixel);
    }
}

#[test]
fn baselines_and_edges_sit_on_device_pixels_and_glyphs_keep_their_places() {
    let document = chapter(1_000);
    let mut layout = lay_out(&document);
    let on_a_pixel = |value: f32, scale: f32| {
        let pixels = f64::from(value) * f64::from(scale);
        (pixels - pixels.round()).abs() < 0.01
    };
    let usual = frame_with(&layout, Overlays::default(), 1.0);
    for scale in [1.0, 1.25, 1.5, 1.7] {
        for _ in 0..5 {
            layout.scroll_by(7.3);
            let selection = Selection {
                anchor: at(&document, 0, 1),
                caret: at(&document, 3, 1),
            };
            let overlays = Overlays {
                selection: Some(selection),
                ..caret_at(selection.anchor)
            };
            let frame = frame_with(&layout, overlays, scale);
            for run in &frame.layer(Layer::Text).glyphs {
                assert!(on_a_pixel(run.origin.y, scale), "{scale}");
            }
            for fill in &frame.layer(Layer::Input).fills {
                assert!(on_a_pixel(fill.area.x, scale) && on_a_pixel(fill.area.right(), scale));
            }
            for fill in &frame.layer(Layer::Selection).fills {
                assert!(on_a_pixel(fill.area.y, scale) && on_a_pixel(fill.area.bottom(), scale));
            }
        }
        layout.scroll_to(0.0);
        let frame = frame_with(&layout, Overlays::default(), scale);
        let pairs = std::iter::zip(
            &usual.layer(Layer::Text).glyphs,
            &frame.layer(Layer::Text).glyphs,
        );
        for (one, other) in pairs {
            assert_eq!((&one.text, &one.glyphs), (&other.text, &other.glyphs));
        }
    }
}

#[test]
fn lines_keep_their_distance_while_scrolling() {
    let document = chapter(1_000);
    let mut layout = lay_out_all(&document);
    let distances = |layout: &DocumentLayout| {
        let frame = frame_with(layout, Overlays::default(), 1.25);
        let runs = &frame.layer(Layer::Text).glyphs;
        let first = runs.iter().position(|run| run.origin.y > 200.0).unwrap();
        (
            runs[first].text.clone(),
            runs[first + 4].origin.y - runs[first].origin.y,
        )
    };
    let mut known = std::collections::HashMap::new();
    for _ in 0..60 {
        layout.scroll_by(0.37);
        let (text, distance) = distances(&layout);
        let before = *known.entry(text).or_insert(distance);
        assert!((before - distance).abs() < 0.01);
    }
}

#[test]
fn the_view_never_leaves_the_document() {
    let document = chapter(5_000);
    let mut layout = lay_out(&document);
    layout.scroll_by(-500.0);
    assert_eq!(layout.top(), 0.0);
    layout.scroll_by(1.0e9);
    assert_near(
        layout.top() + layout.view_height(),
        layout.content_height(),
        0.01,
    );
    let last = document.last_block().unwrap();
    let end = Position::new(last.id, last.text_length());
    let caret = layout.caret_rectangle(end).unwrap();
    let below = TOP_MARGIN + layout_units(6.0);
    assert_near(f64::from(caret.bottom()), f64::from(VIEW - below), 0.1);
}

#[test]
fn revealing_moves_only_as_far_as_needed() {
    let document = chapter(20_000);
    let mut layout = lay_out_all(&document);
    let far = at(&document, 70, 0);
    layout.reveal(far, 30.0, 40.0);
    let caret = layout.caret_rectangle(far).unwrap();
    assert_near(f64::from(caret.bottom()), f64::from(VIEW) - 40.0, 0.1);
    let top = layout.top();
    layout.reveal(far, 30.0, 40.0);
    assert_eq!(layout.top(), top);
    let near = at(&document, 10, 0);
    layout.reveal(near, 30.0, 40.0);
    assert_near(text_position(&mut layout, near), 30.0, 0.1);
}

#[test]
fn movement_crosses_lines_and_paragraphs() {
    let text = format!("one two{LINE_BREAK}three");
    let document = document_of(vec![plain(&text), plain("four five"), plain("")]);
    let mut layout = lay_out(&document);
    let mut go = |from, movement| layout.moved(from, movement, None);
    let start = at(&document, 0, 0);
    assert_eq!(go(start, Movement::Left), start);
    assert_eq!(go(start, Movement::Right), at(&document, 0, 1));
    assert_eq!(go(start, Movement::WordRight), at(&document, 0, 3));
    assert_eq!(go(start, Movement::Up), start);
    assert_eq!(go(start, Movement::LineEnd), at(&document, 0, 7));
    assert_eq!(go(start, Movement::Down), at(&document, 0, 8));
    assert_eq!(go(at(&document, 0, 8), Movement::Down), at(&document, 1, 0));
    assert_eq!(
        go(at(&document, 0, 13), Movement::Right),
        at(&document, 1, 0)
    );
    assert_eq!(
        go(at(&document, 1, 0), Movement::Left),
        at(&document, 0, 13)
    );
    assert_eq!(
        go(at(&document, 1, 0), Movement::WordLeft),
        at(&document, 0, 13)
    );
    assert_eq!(
        go(at(&document, 1, 9), Movement::LineStart),
        at(&document, 1, 0)
    );
    assert_eq!(go(start, Movement::DocumentEnd), at(&document, 2, 0));
    assert_eq!(go(at(&document, 2, 0), Movement::DocumentStart), start);
    assert_eq!(go(at(&document, 2, 0), Movement::Down), at(&document, 2, 0));
}

#[test]
fn a_page_down_and_up_comes_back() {
    let document = chapter(20_000);
    let mut layout = lay_out(&document);
    let start = at(&document, 40, 0);
    layout.centre(start);
    let down = layout.moved(start, Movement::PageDown, None);
    assert!(down != start);
    assert_eq!(layout.moved(down, Movement::PageUp, Some(0.0)), start);
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "don't name everything")]
fn a_forgotten_change_is_noticed() {
    let document = chapter(500);
    let mut layout = lay_out(&document);
    let caret = Selection::at(at(&document, 1, 0));
    let typed = edit::insert_text(&document, caret, "x");
    layout.update(document.apply(&typed).unwrap(), &Changes::none());
}
