#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used)]

mod support;

use odist_core::{
    Alignment, Document, Id, Marks, Node, NodeKind, PageSetup, Position, Selection, StyleRef,
    attribute, edit,
};
use odist_layout::{
    Changes, DocumentLayout, FrameRequest, Movement, Overlays, PictureState, Sheet,
};
use odist_scene::{Bitmap, Fill, Frame, Layer, Point, Rectangle, Turn};
use std::sync::Arc;
use support::tables::*;
use support::*;

const RIGHT_OF_COLUMN: f32 = WIDTH;
const VIEW_LEFT: f32 = 100.0;
const VIEW_TOP: f32 = 20.0;

fn caption(text: &str) -> Node {
    Node {
        style: StyleRef::Caption,
        ..plain(text)
    }
}

fn pages() -> Sheet {
    Sheet::pages(&PageSetup::default())
}

fn finished(nodes: Vec<Node>, sheet: Sheet) -> DocumentLayout {
    let mut layout = lay_out_on(&document_of(nodes), sheet);
    finish(&mut layout);
    layout
}

fn id_at(layout: &DocumentLayout, block: usize) -> Id {
    layout.document().block_at(block).unwrap().id
}

fn area_at(layout: &mut DocumentLayout, block: usize) -> Rectangle {
    let id = id_at(layout, block);
    layout.picture_area(Position::new(id, 0)).unwrap()
}

fn page_holding(layout: &DocumentLayout, area: Rectangle) -> Option<u32> {
    let pages = layout.page_count().unwrap().pages;
    let is_around = |page: &u32| {
        let page = layout.page_area(*page).unwrap();
        area.x >= page.x
            && area.right() <= page.right()
            && area.y >= page.y
            && area.bottom() <= page.bottom()
    };
    (0..pages).find(is_around)
}

fn bitmap() -> Arc<Bitmap> {
    Arc::new(Bitmap {
        width: 1,
        height: 1,
        rgba: vec![255; 4],
    })
}

fn frame_showing(
    layout: &DocumentLayout,
    picture_of: &dyn Fn(&str) -> PictureState,
    scale: f32,
) -> Frame {
    let request = FrameRequest {
        origin: Point {
            x: VIEW_LEFT,
            y: VIEW_TOP,
        },
        scale,
        palette: &PALETTE,
        overlays: Overlays::default(),
    };
    layout.frame_with_pictures(&request, picture_of)
}

fn update_width(layout: &mut DocumentLayout, node: Id, width: u32) {
    let document = layout.document();
    let from = document
        .node(node)
        .unwrap()
        .attributes
        .get("width")
        .cloned();
    let change = odist_core::Transaction::new(vec![odist_core::Operation::SetAttribute {
        node,
        name: "width".into(),
        from,
        to: (width > 0).then(|| width.into()),
    }]);
    apply(layout, &change);
}

#[test]
fn a_picture_follows_alignment_and_its_share_of_the_text_width() {
    let mut layout = finished(
        vec![picture((400, 200)), plain("after")],
        Sheet::endless(WIDTH),
    );
    let id = id_at(&layout, 0);
    let own = area_at(&mut layout, 0);
    assert_eq!((own.x, own.width, own.height), (0.0, 400.0, 200.0));
    update_width(&mut layout, id, 50);
    let left = area_at(&mut layout, 0);
    assert_eq!((left.x, left.width, left.height), (0.0, 300.0, 150.0));
    for (alignment, x) in [(Alignment::Center, 150.0), (Alignment::End, 300.0)] {
        let place = Selection::at(Position::new(id, 0));
        let change = edit::set_alignment(layout.document(), place, alignment);
        apply(&mut layout, &change);
        assert_eq!(area_at(&mut layout, 0), Rectangle { x, ..left });
    }
    update_width(&mut layout, id, 100);
    assert_eq!(area_at(&mut layout, 0).width, RIGHT_OF_COLUMN);
}

#[test]
fn a_picture_wider_than_the_text_shrinks_to_it() {
    let mut layout = finished(vec![picture((1_200, 300))], Sheet::endless(WIDTH));
    let area = area_at(&mut layout, 0);
    assert_eq!((area.width, area.height), (WIDTH, WIDTH / 4.0));
}

#[test]
fn text_goes_on_below_a_picture_and_its_height_is_known_before_it_is_laid_out() {
    let nodes = || vec![plain("before"), picture((300, 5_000)), plain("after")];
    let mut layout = lay_out(&document_of(nodes()));
    let estimated = layout.content_height();
    finish(&mut layout);
    assert_near(layout.content_height(), estimated, 6.0);
    let area = area_at(&mut layout, 1);
    let after = at(layout.document(), 2, 0);
    assert!(layout.caret_rectangle(after).unwrap().y >= area.bottom());
}

#[test]
fn an_indent_moves_a_picture_but_the_first_line_indent_does_not() {
    let indented = with(picture((900, 300)), "indentStart", 36);
    let indented = with(indented, "firstLineIndent", 36);
    let mut layout = finished(vec![indented], Sheet::endless(WIDTH));
    let area = area_at(&mut layout, 0);
    assert_eq!((area.x, area.right()), (48.0, WIDTH));
}

#[test]
fn on_pages_a_picture_is_never_cut_and_keeps_its_caption_beside_it() {
    let lines = "line\u{2028}".repeat(24);
    let nodes = vec![plain(&lines), picture((500, 480)), caption("The caption")];
    let mut layout = finished(nodes, pages());
    let id = id_at(&layout, 1);
    let mut pages_seen = Vec::new();
    for width in [30, 60, 80, 90, 100, 0] {
        update_width(&mut layout, id, width);
        let area = area_at(&mut layout, 1);
        let page = page_holding(&layout, area).unwrap();
        let below = at(layout.document(), 2, 0);
        assert_eq!(layout.page_of(below), Some(page), "{width}");
        pages_seen.push(page);
    }
    assert!(pages_seen.contains(&0) && pages_seen.contains(&1));
}

#[test]
fn a_picture_taller_than_the_page_is_made_to_fit_with_all_of_its_caption() {
    for words in ["short", &"many words in a caption ".repeat(30)] {
        let nodes = vec![plain("before"), picture((500, 5_000)), caption(words)];
        let mut layout = finished(nodes, pages());
        let area = area_at(&mut layout, 1);
        let page = page_holding(&layout, area).unwrap();
        assert_near(f64::from(area.height), f64::from(area.width) * 10.0, 0.1);
        assert!(area.height > 600.0);
        let end = layout.document().block_at(2).unwrap().text_length();
        let end = at(layout.document(), 2, end);
        assert_eq!(layout.page_of(end), Some(page));
    }
}

#[test]
fn a_picture_shrinks_when_its_caption_grows_and_when_the_page_turns() {
    let nodes = vec![picture((500, 5_000)), caption("short")];
    let mut layout = finished(nodes, pages());
    let before = area_at(&mut layout, 0);
    let place = Selection::at(at(layout.document(), 1, 0));
    let change = edit::insert_text(layout.document(), place, &"more words ".repeat(60));
    apply(&mut layout, &change);
    finish(&mut layout);
    let with_long_caption = area_at(&mut layout, 0);
    assert!(with_long_caption.height < before.height - 40.0);
    layout.set_sheet(Sheet::pages(&PageSetup {
        landscape: true,
        ..PageSetup::default()
    }));
    finish(&mut layout);
    let turned = area_at(&mut layout, 0);
    assert!(turned.height < with_long_caption.height - 100.0);
    assert!(page_holding(&layout, turned).is_some());
}

#[test]
fn only_the_page_height_changing_also_fits_pictures_again() {
    let mut layout = finished(vec![picture((100, 5_000))], pages());
    let before = area_at(&mut layout, 0);
    let mut setup = PageSetup::default();
    setup.margins.top += 40.0;
    layout.set_sheet(Sheet::pages(&setup));
    finish(&mut layout);
    let after = area_at(&mut layout, 0);
    assert!(after.height < before.height - 30.0);
    assert!(page_holding(&layout, after).is_some());
}

fn picture_in_cell(attributes: &[(&'static str, &'static str)]) -> (Vec<Node>, usize) {
    let mut rows = cells(&LETTERS);
    rows[0][1].attributes = attributes.to_vec();
    let mut nodes = table_nodes(None, rows);
    let text = nodes
        .iter()
        .position(|node| node.text().is_some_and(|text| text.as_str() == "bbb"));
    let parent = nodes[text.unwrap()].parent.unwrap();
    nodes[text.unwrap()] = picture((420, 240)).inside(parent);
    (nodes, 1)
}

#[test]
fn pictures_fit_into_cells_boxes_and_turned_text() {
    for sheet in [Sheet::endless(WIDTH), pages()] {
        let (nodes, block) = picture_in_cell(&[]);
        let mut layout = finished(nodes, sheet.clone());
        let across = area_at(&mut layout, block);
        assert_near(f64::from(across.width / across.height), 420.0 / 240.0, 0.01);
        let cell = layout.document().node(id_at(&layout, block)).unwrap();
        let cell = layout.cell_areas(cell.parent.unwrap())[0];
        assert!(across.x > cell.x && across.right() < cell.right());
        assert!(across.y > cell.y && across.bottom() < cell.bottom());
        for (direction, turn) in [("up", Turn::Up), ("down", Turn::Down)] {
            let (nodes, block) = picture_in_cell(&[(attribute::TEXT_DIRECTION, direction)]);
            let mut layout = finished(nodes, sheet.clone());
            let area = area_at(&mut layout, block);
            assert_near(f64::from(area.height / area.width), 420.0 / 240.0, 0.01);
            assert!(area.height > 40.0);
            let cell = layout.document().node(id_at(&layout, block)).unwrap();
            let cell = layout.cell_areas(cell.parent.unwrap())[0];
            assert!(area.x > cell.x && area.right() < cell.right());
            assert!(area.y > cell.y && area.bottom() < cell.bottom());
            let ready = bitmap();
            let picture_of = |_: &str| PictureState::Ready(ready.clone());
            let frame = frame_showing(&layout, &picture_of, 1.0);
            assert_eq!(frame.layer(Layer::Text).pictures[0].turn, turn);
        }
        let around = Node::container(NodeKind::Callout);
        let inside = picture((420, 5_000)).inside(around.id);
        let mut layout = finished(vec![around, inside], sheet);
        let area = area_at(&mut layout, 0);
        let boxed = layout.box_areas(layout.document().roots()[0]);
        assert_eq!(boxed.len(), 1);
        assert!(area.x > boxed[0].x && area.y > boxed[0].y);
        assert!(area.bottom() < boxed[0].bottom());
    }
}

#[test]
fn text_beside_a_picture_in_a_turned_cell_leaves_it_the_rest_of_the_width() {
    let (mut nodes, _) = picture_in_cell(&[(attribute::TEXT_DIRECTION, "up")]);
    let index = nodes
        .iter()
        .position(|node| node.kind == NodeKind::Image)
        .unwrap();
    let cell = nodes[index].parent.unwrap();
    let alone = area_at(&mut finished(nodes.clone(), pages()), 1);
    nodes.insert(index + 1, plain("words below the picture").inside(cell));
    let mut layout = finished(nodes, pages());
    let area = area_at(&mut layout, 1);
    assert!(area.width < alone.width - 10.0);
    let cell = layout.cell_areas(cell)[0];
    let text = at(layout.document(), 2, 0);
    let caret = layout.caret_rectangle(text).unwrap();
    assert!(caret.x >= area.right() && caret.right() < cell.right());
}

#[test]
fn a_row_with_a_turned_picture_is_as_high_as_the_picture_is_long() {
    let huge = [("height", 4_000.into())];
    let in_text = with_a_picture_in_the_text(picture_mark((420, 240), &huge));
    let shapes = [picture((420, 240)), picture((420, 2_400)), in_text];
    for direction in ["up", "down"] {
        for (shape, share) in shapes.iter().zip([0, 0, 0]).chain([(&shapes[0], 50)]) {
            let (mut nodes, _) = picture_in_cell(&[(attribute::TEXT_DIRECTION, direction)]);
            let index = nodes
                .iter()
                .position(|node| node.kind == NodeKind::Image)
                .unwrap();
            let cell = nodes[index].parent.unwrap();
            nodes[index] = with(shape.clone(), "width", share).inside(cell);
            nodes.insert(index + 1, plain("beside it").inside(cell));
            let is_in_text = shape.text().is_some();
            let mut layout = finished(nodes, pages());
            let area = in_text_or_alone(&mut layout, is_in_text);
            let beside = at(layout.document(), 2, 0);
            let end = layout.document().node(beside.node).unwrap().text_length();
            let words = [0, end].map(|offset| {
                let place = Position::new(beside.node, offset);
                layout.caret_rectangle(place).unwrap().y
            });
            let longest = area.height.max((words[0] - words[1]).abs());
            let wanted = if share == 50 {
                area.height * 2.0
            } else {
                longest
            };
            let cell = layout.cell_areas(cell)[0];
            let around = if is_in_text { 100.0 } else { 24.0 };
            assert!(cell.height >= wanted, "{direction} {share}");
            assert!(
                cell.height < wanted + around,
                "{direction} {share}: {cell:?} {area:?}"
            );
        }
    }
}

fn in_text_or_alone(layout: &mut DocumentLayout, is_in_text: bool) -> Rectangle {
    in_text(layout, 1, if is_in_text { 5 } else { 0 })
}

#[test]
fn a_picture_is_drawn_with_its_bitmap_on_whole_pixels() {
    let layout = finished(vec![picture((401, 200))], Sheet::endless(WIDTH));
    let ready = bitmap();
    let picture_of = |asset: &str| {
        assert_eq!(asset, ASSET);
        PictureState::Ready(ready.clone())
    };
    let frame = frame_showing(&layout, &picture_of, 1.5);
    let [shown] = &frame.layer(Layer::Text).pictures[..] else {
        panic!("one picture is expected");
    };
    assert!(Arc::ptr_eq(&shown.bitmap, &ready));
    assert_eq!(shown.area.x, VIEW_LEFT);
    for edge in [
        shown.area.x,
        shown.area.y,
        shown.area.right(),
        shown.area.bottom(),
    ] {
        assert_near(f64::from(edge * 1.5).fract(), 0.0, 0.001);
    }
    assert!(frame.layer(Layer::Shading).fills.is_empty());
}

#[test]
fn a_picture_that_is_not_there_yet_is_grey_and_a_missing_one_says_so() {
    let mut layout = finished(vec![picture((300, 100))], Sheet::endless(WIDTH));
    let loading = frame(&layout);
    let grey = [Fill {
        area: Rectangle::new(VIEW_LEFT, VIEW_TOP + TOP_MARGIN, 300.0, 100.0),
        color: PALETTE.line_numbers.with_alpha(0.15),
    }];
    assert_eq!(loading.layer(Layer::Shading).fills, grey);
    assert!(loading.layer(Layer::Text).glyphs.is_empty());
    let picture_of = |_: &str| PictureState::Missing;
    let text_of = |layout: &DocumentLayout| {
        let missing = frame_showing(layout, &picture_of, 1.0);
        assert_eq!(missing.layer(Layer::Shading).fills, grey);
        let glyphs = &missing.layer(Layer::Text).glyphs;
        glyphs
            .iter()
            .map(|run| run.text.to_string())
            .collect::<String>()
    };
    assert_eq!(text_of(&layout), "This image is missing or damaged");
    layout.set_missing_picture_text("Lost".into());
    assert_eq!(text_of(&layout), "Lost");
}

#[test]
fn the_caret_on_a_picture_is_an_outline_with_handles() {
    let nodes = vec![plain("before"), picture((400, 200)), picture((30, 30))];
    let mut layout = finished(nodes, Sheet::endless(WIDTH));
    for (block, handles) in [(1, 4), (2, 1)] {
        let position = at(layout.document(), block, 0);
        let area = area_at(&mut layout, block);
        let found = layout.picture_handles(Selection::at(position));
        assert_eq!(found.len(), handles);
        let last = found.last().unwrap();
        assert_eq!(
            (last.corner.x, last.corner.y),
            (area.right(), area.bottom())
        );
        assert!(last.is_on_the_right);
        let shown = frame_with(&layout, caret_at(position), 1.0);
        let fills = &shown.layer(Layer::Input).fills;
        assert_eq!(fills.len(), 4 + handles);
        assert!(fills.iter().all(|fill| fill.color == PALETTE.caret));
        assert_eq!(fills[0].area.width, area.width);
    }
    let text = at(layout.document(), 0, 0);
    assert!(layout.picture_handles(Selection::at(text)).is_empty());
}

#[test]
fn a_picture_inside_a_selection_is_tinted() {
    let nodes = vec![plain("before"), picture((400, 200)), plain("after")];
    let mut layout = finished(nodes, Sheet::endless(WIDTH));
    let selection = Selection {
        anchor: at(layout.document(), 0, 2),
        caret: at(layout.document(), 2, 2),
    };
    let overlays = Overlays {
        selection: Some(selection),
        ..caret_at(selection.caret)
    };
    let shown = frame_with(&layout, overlays, 1.0);
    let color = PALETTE.selection.with_alpha(0.4);
    let tinted = shown.layer(Layer::Input).fills.iter();
    let tinted: Vec<_> = tinted.filter(|fill| fill.color == color).collect();
    assert_eq!(tinted.len(), 1);
    let area = area_at(&mut layout, 1);
    assert_eq!(
        (tinted[0].area.width, tinted[0].area.height),
        (area.width, area.height)
    );
}

#[test]
fn a_picture_is_found_by_a_point_and_passed_by_the_caret() {
    let nodes = vec![plain("before"), picture((400, 200)), plain("after")];
    let mut layout = finished(nodes, Sheet::endless(WIDTH));
    let id = id_at(&layout, 1);
    let area = area_at(&mut layout, 1);
    let y = area.y + 50.0;
    assert_eq!(
        layout.picture_at(Point { x: 390.0, y }),
        Some(Position::new(id, 0))
    );
    assert_eq!(layout.picture_at(Point { x: 410.0, y }), None);
    let before = at(layout.document(), 0, 6);
    let on_picture = Position::new(id, 0);
    let after = at(layout.document(), 2, 0);
    assert_eq!(layout.moved(before, Movement::Right, None), on_picture);
    assert_eq!(layout.moved(on_picture, Movement::Right, None), after);
    assert_eq!(
        layout.moved(on_picture, Movement::Down, None).node,
        after.node
    );
    assert_eq!(layout.moved(after, Movement::Up, None), on_picture);
}

#[test]
fn only_pictures_in_view_are_wanted_with_those_of_repeated_rows() {
    let far = with(picture((300, 100)), "asset", "far away");
    let mut nodes = vec![picture((300, 100)), picture((300, 100))];
    nodes.extend((0..100).map(|_| plain("words")));
    nodes.push(far);
    let mut layout = finished(nodes, Sheet::endless(WIDTH));
    assert_eq!(layout.visible_pictures(), [ASSET.into()]);
    layout.scroll_to(f64::MAX);
    assert_eq!(layout.visible_pictures(), ["far away".into()]);

    let mut rows = cells(&LETTERS);
    let long = "\u{2028}".repeat(20);
    rows[1][0].text.clone_from(&long.repeat(2));
    rows[2][0].text = long.repeat(2);
    let mut nodes = table_nodes(None, rows);
    nodes[1] = with(nodes[1].clone(), attribute::HEADER, "true");
    let cell = nodes[3].parent.unwrap();
    nodes[3] = picture((100, 50)).inside(cell);
    let mut layout = finished(nodes, pages());
    assert!(layout.page_count().unwrap().pages > 1);
    let second = layout.page_area(1).unwrap();
    layout.scroll_to(f64::from(second.y) + 60.0);
    assert_eq!(layout.visible_pictures(), [ASSET.into()]);
    let ready = bitmap();
    let picture_of = |_: &str| PictureState::Ready(ready.clone());
    let shown = frame_showing(&layout, &picture_of, 1.0);
    assert_eq!(shown.layer(Layer::RepeatedRows).pictures.len(), 1);
}

#[test]
fn a_picture_without_a_size_takes_one_line() {
    let broken = Node::new(NodeKind::Image, odist_core::Content::Leaf);
    let mut layout = finished(vec![broken, plain("after")], pages());
    let id = id_at(&layout, 0);
    assert_eq!(layout.picture_area(Position::new(id, 0)), None);
    assert!(layout.visible_pictures().is_empty());
}

#[test]
fn a_picture_makes_room_as_soon_as_the_text_below_becomes_its_caption() {
    let nodes = vec![picture((500, 5_000)), plain(&"words ".repeat(90))];
    let mut layout = finished(nodes, pages());
    let alone = area_at(&mut layout, 0);
    let below = Selection::at(at(layout.document(), 1, 0));
    let captioned = edit::set_style(layout.document(), below, StyleRef::Caption);
    apply(&mut layout, &captioned);
    finish(&mut layout);
    let with_caption = area_at(&mut layout, 0);
    assert!(with_caption.height < alone.height - 20.0);
    let plain_again = edit::set_style(layout.document(), below, StyleRef::Body);
    apply(&mut layout, &plain_again);
    finish(&mut layout);
    assert_eq!(area_at(&mut layout, 0), alone);
}

#[test]
fn the_caption_of_a_picture_does_not_move_with_a_table_below_it() {
    let mut rows = cells(&LETTERS);
    rows[0][0].text = "\u{2028}".repeat(20);
    let mut nodes = vec![picture((500, 600)), caption("Of the picture")];
    nodes.extend(table_nodes(None, rows));
    let mut layout = finished(nodes, pages());
    let pages = [0, 1, 2].map(|block| {
        let place = at(layout.document(), block, 0);
        layout.page_of(place)
    });
    assert_eq!(pages, [Some(0), Some(0), Some(1)]);
}

#[test]
fn a_finished_layout_is_the_same_whether_the_picture_or_the_caption_came_first() {
    let document: Document = document_of(vec![
        plain("before"),
        picture((500, 5_000)),
        caption(&"words of a long caption ".repeat(40)),
    ]);
    let mut at_once = lay_out_on(&document, pages());
    finish(&mut at_once);
    let mut in_steps = lay_out_on(&document, pages());
    let last = at(&document, 2, 0);
    in_steps.caret_rectangle(last).unwrap();
    in_steps.update(document.clone(), &Changes::unknown());
    finish(&mut in_steps);
    in_steps.scroll_to(0.0);
    at_once.scroll_to(0.0);
    assert_eq!(area_at(&mut in_steps, 1), area_at(&mut at_once, 1));
}

const OBJECT: &str = "\u{FFFC}";

#[test]
fn a_picture_out_of_view_that_gets_a_caption_leaves_no_empty_page() {
    let lines = "a line\u{2028}".repeat(90);
    let nodes = vec![plain(&lines), picture((300, 3_000)), plain("below")];
    let mut layout = finished(nodes, pages());
    let below = Selection::at(at(layout.document(), 2, 0));
    let words = "a caption of several words ".repeat(20);
    let written = edit::insert_text(layout.document(), below, &words);
    apply(&mut layout, &written);
    let captioned = edit::set_style(layout.document(), below, StyleRef::Caption);
    apply(&mut layout, &captioned);
    layout.take_finished();
    assert!(layout.is_finished());
    let mut fresh = lay_out_on(layout.document(), pages());
    finish(&mut fresh);
    assert_eq!(layout.page_count(), fresh.page_count());
    assert!((layout.content_height() - fresh.content_height()).abs() < 0.01);
}

fn with_a_picture_in_the_text(mark: Marks) -> Node {
    let parts = [
        ("take ", Marks::default()),
        (OBJECT, mark),
        (" sword", Marks::default()),
    ];
    Node::paragraph(text_of(&parts))
}

fn in_text(layout: &mut DocumentLayout, block: usize, offset: u32) -> Rectangle {
    let position = at(layout.document(), block, offset);
    layout.picture_area(position).unwrap()
}

#[test]
fn a_picture_in_the_text_is_as_high_as_the_text_and_stands_on_its_line() {
    let node = with_a_picture_in_the_text(picture_mark((200, 100), &[]));
    let mut layout = finished(vec![node], Sheet::endless(WIDTH));
    let area = in_text(&mut layout, 0, 5);
    assert_near(f64::from(area.width), f64::from(area.height) * 2.0, 0.01);
    let line = caret(&mut layout, 0, 0);
    assert!(area.height < line.height && area.height * 2.0 > line.height);
    assert_near(
        f64::from(caret(&mut layout, 0, 5).x),
        f64::from(area.x),
        0.5,
    );
    assert_near(
        f64::from(caret(&mut layout, 0, 6).x),
        f64::from(area.right()),
        0.5,
    );
    let ready = bitmap();
    let shown = frame_showing(&layout, &|_| PictureState::Ready(ready.clone()), 1.0);
    let drawn = &shown.layer(Layer::Text).pictures;
    assert_eq!(drawn.len(), 1);
    let baseline = shown.layer(Layer::Text).glyphs[0].origin.y;
    assert_near(f64::from(drawn[0].area.bottom()), f64::from(baseline), 1.0);
}

fn caret(layout: &mut DocumentLayout, block: usize, offset: u32) -> Rectangle {
    let position = at(layout.document(), block, offset);
    layout.caret_rectangle(position).unwrap()
}

#[test]
fn a_picture_in_the_text_follows_the_text_size_its_height_and_its_position() {
    let area_with = |mark: Marks| {
        let node = with_a_picture_in_the_text(mark);
        let mut layout = finished(vec![node], Sheet::endless(WIDTH));
        in_text(&mut layout, 0, 5)
    };
    let usual = area_with(picture_mark((100, 100), &[]));
    let in_large_text = area_with(Marks {
        size_tenths: Some(400),
        ..picture_mark((100, 100), &[])
    });
    assert_near(f64::from(in_large_text.height), 400.0 / 7.5, 0.01);
    let higher = area_with(picture_mark((100, 100), &[("height", 250.into())]));
    assert_near(
        f64::from(higher.height),
        f64::from(usual.height) * 2.5,
        0.01,
    );
    let small = [("height", 50.into())];
    let on_the_line = area_with(picture_mark((100, 100), &small));
    let small = [("height", 50.into()), ("position", "center".into())];
    let centered = area_with(picture_mark((100, 100), &small));
    let raised = f64::from(on_the_line.y - centered.y);
    assert_near(raised, f64::from(usual.height) * (0.35 - 0.25), 0.01);
}

#[test]
fn a_large_picture_in_the_text_stays_within_the_line_and_the_page() {
    let huge = [("height", 4_000.into())];
    let wide = with_a_picture_in_the_text(picture_mark((1_000, 100), &huge));
    let mut layout = finished(vec![wide], Sheet::endless(WIDTH));
    let area = in_text(&mut layout, 0, 5);
    assert_near(f64::from(area.width), f64::from(WIDTH), 0.01);
    let tall = with_a_picture_in_the_text(picture_mark((10, 1_000), &huge));
    let mut layout = finished(vec![plain("before"), tall], pages());
    let area = in_text(&mut layout, 1, 5);
    assert!(area.height > 300.0);
    assert!(page_holding(&layout, area).is_some());
    layout.set_sheet(Sheet::pages(&PageSetup {
        landscape: true,
        ..PageSetup::default()
    }));
    finish(&mut layout);
    let turned = in_text(&mut layout, 1, 5);
    assert!(turned.height < area.height);
    assert!(page_holding(&layout, turned).is_some());
}

#[test]
fn a_picture_in_turned_text_stays_within_the_width_of_the_cell() {
    let mut rows = cells(&LETTERS);
    rows[0][1].attributes = vec![(attribute::TEXT_DIRECTION, "up")];
    let mut nodes = table_nodes(None, rows);
    let index = nodes
        .iter()
        .position(|node| node.text().is_some_and(|text| text.as_str() == "bbb"))
        .unwrap();
    let cell = nodes[index].parent.unwrap();
    let huge = [("height", 4_000.into())];
    nodes[index] = with_a_picture_in_the_text(picture_mark((100, 100), &huge)).inside(cell);
    let mut layout = finished(nodes, pages());
    let area = in_text(&mut layout, 1, 5);
    let cell = layout.cell_areas(cell)[0];
    assert!(area.width > 40.0);
    assert!(area.x >= cell.x && area.right() <= cell.right());
}

#[test]
fn pictures_beside_each_other_with_the_same_marks_are_drawn_each() {
    let mark = picture_mark((100, 100), &[]);
    let two = Node::paragraph(text_of(&[("\u{FFFC}\u{FFFC}", mark)]));
    let mut layout = finished(vec![two], Sheet::endless(WIDTH));
    let (first, second) = (in_text(&mut layout, 0, 0), in_text(&mut layout, 0, 1));
    assert_near(f64::from(second.x), f64::from(first.right()), 0.01);
    let middle = Point {
        x: second.x + 5.0,
        y: second.y + 5.0,
    };
    assert_eq!(layout.picture_at(middle), Some(at(layout.document(), 0, 1)));
    assert_eq!(layout.visible_pictures(), [ASSET.into()]);
}

#[test]
fn a_selected_picture_in_the_text_has_an_outline_and_others_are_tinted() {
    let node = with_a_picture_in_the_text(picture_mark((100, 100), &[("height", 400.into())]));
    let mut layout = finished(vec![node], Sheet::endless(WIDTH));
    let area = in_text(&mut layout, 0, 5);
    let select = |from: u32, to: u32| Selection {
        anchor: at(layout.document(), 0, from),
        caret: at(layout.document(), 0, to),
    };
    let input_of = |selection: Selection| {
        let overlays = Overlays {
            selection: Some(selection),
            ..Overlays::default()
        };
        let shown = frame_with(&layout, overlays, 1.0);
        shown.layer(Layer::Input).fills.clone()
    };
    let alone = input_of(select(6, 5));
    assert_eq!(alone.len(), 8);
    assert!(alone.iter().all(|fill| fill.color == PALETTE.caret));
    let around = input_of(select(0, 8));
    assert_eq!(around.len(), 1);
    assert_near(f64::from(around[0].area.width), f64::from(area.width), 1.0);
    assert!(input_of(select(0, 5)).is_empty());
    assert!(input_of(select(6, 8)).is_empty());
    let (only, text) = (select(5, 6), select(0, 2));
    assert_eq!(layout.picture_handles(only).len(), 4);
    assert!(layout.picture_handles(text).is_empty());
}

#[test]
fn typed_letters_that_are_not_in_the_document_yet_push_the_picture_on() {
    let node = with_a_picture_in_the_text(picture_mark((100, 100), &[]));
    let mut layout = finished(vec![node], Sheet::endless(WIDTH));
    let before = in_text(&mut layout, 0, 5);
    layout.set_composition(Some(odist_layout::Composition {
        position: at(layout.document(), 0, 2),
        text: "かな".into(),
        caret: 2,
    }));
    let pushed = in_text(&mut layout, 0, 5);
    assert!(pushed.x > before.x + 10.0);
}

#[test]
fn an_unknown_object_is_a_grey_square_as_high_as_the_text() {
    let mark = Marks {
        object: Some(Arc::new(odist_core::InlineObject {
            kind: "someone.else/sticker".into(),
            data: serde_json::Value::Null,
        })),
        ..Marks::default()
    };
    let mut layout = finished(
        vec![with_a_picture_in_the_text(mark)],
        Sheet::endless(WIDTH),
    );
    let position = at(layout.document(), 0, 5);
    assert_eq!(layout.picture_area(position), None);
    assert!(layout.visible_pictures().is_empty());
    let shown = frame(&layout);
    let [square] = &shown.layer(Layer::Shading).fills[..] else {
        panic!("one square is expected");
    };
    assert_near(
        f64::from(square.area.width),
        f64::from(square.area.height),
        1.0,
    );
}

fn picture_only() -> Node {
    Node::paragraph(text_of(&[(OBJECT, picture_mark((200, 100), &[]))]))
}

#[test]
fn a_paragraph_that_holds_only_a_picture_follows_its_alignment_and_has_two_places() {
    for sheet in [Sheet::endless(WIDTH), pages()] {
        for alignment in ["start", "center", "end"] {
            let node = with(picture_only(), attribute::ALIGNMENT, alignment);
            let mut layout = finished(vec![node, plain("after")], sheet.clone());
            let area = in_text(&mut layout, 0, 0);
            let (before, after) = (caret(&mut layout, 0, 0), caret(&mut layout, 0, 1));
            assert_near(f64::from(before.x), f64::from(area.x), 0.5);
            assert_near(f64::from(after.x), f64::from(area.right()), 0.5);
            let line = layout.line_area(id_at(&layout, 0), 0).unwrap().area;
            let spare = match alignment {
                "center" => (line.width - area.width) / 2.0,
                "end" => line.width - area.width,
                _ => 0.0,
            };
            assert_near(f64::from(area.x - line.x), f64::from(spare), 0.5);
            assert!(area.y >= line.y && area.bottom() <= line.bottom());
            assert!(caret(&mut layout, 1, 0).y >= line.bottom());
            for (x, offset) in [(area.x + 2.0, 0), (area.right() - 2.0, 1)] {
                let y = area.y + 2.0;
                let hit = layout.hit_test(Point { x, y });
                assert_eq!(hit, Some(at(layout.document(), 0, offset)));
            }
        }
    }
}

#[test]
fn a_picture_in_right_to_left_text_stands_between_its_neighbours() {
    let mark = picture_mark((200, 100), &[]);
    let words = text_of(&[
        ("שלום ", Marks::default()),
        (OBJECT, mark),
        (" עולם", Marks::default()),
    ]);
    let mut layout = finished(vec![Node::paragraph(words)], Sheet::endless(WIDTH));
    let area = in_text(&mut layout, 0, 5);
    assert!(area.x > WIDTH / 2.0 && area.right() < WIDTH);
    let edge = |layout: &mut DocumentLayout, offset| f64::from(caret(layout, 0, offset).x);
    assert_near(edge(&mut layout, 5), f64::from(area.right()), 0.5);
    assert_near(edge(&mut layout, 6), f64::from(area.x), 0.5);
    assert!(edge(&mut layout, 0) > f64::from(area.right()));
    assert!(edge(&mut layout, 11) < f64::from(area.x));
    let middle = Point {
        x: area.x + area.width / 2.0,
        y: area.y + area.height / 2.0,
    };
    assert_eq!(layout.picture_at(middle), Some(at(layout.document(), 0, 5)));
}

#[test]
fn a_picture_in_a_list_stands_behind_the_marker() {
    let item = |node: Node| with(node, attribute::LIST, serde_json::json!({"kind": "number"}));
    let large = picture_mark((100, 100), &[("height", 400.into())]);
    let alone = Node::paragraph(text_of(&[(OBJECT, large)]));
    let nodes = vec![item(plain("text")), item(alone), item(plain("after"))];
    let mut layout = finished(nodes, pages());
    let area = in_text(&mut layout, 1, 0);
    let text = caret(&mut layout, 0, 0);
    assert_near(f64::from(area.x), f64::from(text.x), 0.5);
    let shown = frame(&layout);
    let runs = &shown.layer(Layer::Text).glyphs;
    let markers: Vec<_> = runs.iter().filter(|run| run.text.ends_with('.')).collect();
    assert_eq!(markers.len(), 3);
    let baseline = f64::from(markers[1].origin.y);
    assert_near(baseline, f64::from(VIEW_TOP + area.bottom()), 1.0);
    assert!(markers[1].origin.x < VIEW_LEFT + area.x);
    assert!(caret(&mut layout, 2, 0).y >= area.bottom());
}

#[test]
fn a_picture_in_the_text_of_a_box_or_a_cell_stays_inside_it() {
    let huge = [("height", 4_000.into())];
    let large = || with_a_picture_in_the_text(picture_mark((300, 100), &huge));
    for sheet in [Sheet::endless(WIDTH), pages()] {
        let around = Node::container(NodeKind::Callout);
        let inside = large().inside(around.id);
        let mut layout = finished(vec![around, inside], sheet.clone());
        let area = in_text(&mut layout, 0, 5);
        let boxed = layout.box_areas(layout.document().roots()[0]);
        assert_eq!(boxed.len(), 1);
        assert!(area.x > boxed[0].x && area.right() < boxed[0].right());
        assert!(area.y > boxed[0].y && area.bottom() < boxed[0].bottom());

        let (mut nodes, _) = picture_in_cell(&[]);
        let index = nodes
            .iter()
            .position(|node| node.kind == NodeKind::Image)
            .unwrap();
        let cell = nodes[index].parent.unwrap();
        nodes[index] = large().inside(cell);
        let mut layout = finished(nodes, sheet);
        let area = in_text(&mut layout, 1, 5);
        let cell = layout.cell_areas(cell)[0];
        assert!(area.x > cell.x && area.right() < cell.right());
        assert!(area.y > cell.y && area.bottom() < cell.bottom());
    }
}

fn hostile_values() -> Vec<serde_json::Value> {
    vec![
        0.into(),
        (-5).into(),
        0.000_001.into(),
        1e300.into(),
        (-1e300).into(),
        u64::MAX.into(),
        i64::MIN.into(),
        "40".into(),
        "".into(),
        true.into(),
        serde_json::Value::Null,
        serde_json::json!([1, 2]),
        serde_json::json!({"a": 1}),
    ]
}

fn assert_is_sound(layout: &mut DocumentLayout, offset: u32, what: &str) {
    let on_pages = layout.page_count().is_some();
    let position = at(layout.document(), 0, offset);
    if let Some(area) = layout.picture_area(position) {
        assert!(area.width >= 1.0 && area.height >= 1.0, "{what}: {area:?}");
        assert!(area.right() <= WIDTH + 200.0, "{what}: {area:?}");
        assert!(
            !on_pages || page_holding(layout, area).is_some(),
            "{what}: {area:?}"
        );
    }
    let height = layout.content_height();
    assert!(height.is_finite() && height < 100_000.0, "{what}");
    let after = layout.caret_rectangle(at(layout.document(), 1, 0)).unwrap();
    let own = layout.caret_rectangle(position).unwrap();
    assert!(after.y >= own.y || on_pages, "{what}");
    frame(layout);
}

#[test]
fn hostile_values_give_a_picture_of_a_possible_size_or_none() {
    let names = [
        "asset",
        "pixelWidth",
        "pixelHeight",
        "width",
        "height",
        "position",
    ];
    for sheet in [Sheet::endless(WIDTH), pages()] {
        for name in names {
            for value in hostile_values() {
                let what = format!("{name}: {value}");
                let own_line = with(picture((300, 200)), name, value.clone());
                let mut layout = finished(vec![own_line, plain("after")], sheet.clone());
                assert_is_sound(&mut layout, 0, &what);
                let mark = picture_mark((300, 200), &[(name, value)]);
                let nodes = vec![with_a_picture_in_the_text(mark), plain("after")];
                assert_is_sound(&mut finished(nodes, sheet.clone()), 5, &what);
            }
        }
    }
}

#[test]
fn pictures_of_extreme_shapes_stay_within_the_line_and_the_page() {
    let most = 65_535;
    for (width, height) in [(most, 1), (1, most), (1, 1), (most, most)] {
        let what = format!("{width} × {height}");
        for sheet in [Sheet::endless(WIDTH), pages()] {
            let nodes = vec![picture((width, height)), plain("after")];
            let mut layout = finished(nodes, sheet.clone());
            assert_is_sound(&mut layout, 0, &what);
            let widest = layout.line_area(id_at(&layout, 0), 0).unwrap().area.width;
            for share in [25, 100, 4_000] {
                let mark = picture_mark((width, height), &[("height", share.into())]);
                let nodes = vec![with_a_picture_in_the_text(mark), plain("after")];
                let mut layout = finished(nodes, sheet.clone());
                assert_is_sound(&mut layout, 5, &what);
                assert!(in_text(&mut layout, 0, 5).width <= widest + 0.01, "{what}");
            }
        }
    }
}

#[test]
fn an_empty_picture_object_without_a_size_is_a_grey_square() {
    let mark = picture_mark((0, 0), &[]);
    let layout = finished(
        vec![with_a_picture_in_the_text(mark)],
        Sheet::endless(WIDTH),
    );
    assert!(layout.visible_pictures().is_empty());
    assert_eq!(frame(&layout).layer(Layer::Shading).fills.len(), 1);
}

#[test]
fn the_words_for_a_missing_picture_stay_inside_it() {
    let missing = |_: &str| PictureState::Missing;
    for (width, most_lines) in [(100, 1), (30, 2), (8, 0)] {
        let node = with(picture((300, 200)), "width", width);
        let mut layout = finished(vec![node], Sheet::endless(WIDTH));
        let area = area_at(&mut layout, 0);
        let shown = frame_showing(&layout, &missing, 1.0);
        let runs = &shown.layer(Layer::Text).glyphs;
        let mut lines: Vec<f32> = runs.iter().map(|run| run.origin.y).collect();
        lines.dedup();
        assert_eq!(lines.len(), most_lines, "{width}");
        for run in runs {
            let end = run.glyphs.iter().map(|glyph| glyph.x).fold(0.0, f32::max);
            assert!(run.origin.x + end < VIEW_LEFT + area.right());
            assert!(run.origin.y < VIEW_TOP + area.bottom());
        }
    }
}

#[test]
fn a_grabbed_corner_tells_the_share_of_the_text_width() {
    let nodes = vec![plain("before"), picture((400, 200))];
    let mut layout = finished(nodes, Sheet::endless(WIDTH));
    let position = at(layout.document(), 1, 0);
    let selection = Selection::at(position);
    let area = area_at(&mut layout, 1);
    let corner = |x: f32| Point {
        x,
        y: area.bottom(),
    };
    let one_percent = area.width / layout.picture_percent(position).unwrap();
    assert!((one_percent * 100.0 - WIDTH).abs() < 0.5);
    let right = layout
        .grab_picture(selection, corner(area.right()))
        .unwrap();
    let left = layout.grab_picture(selection, corner(area.x)).unwrap();
    let wider = (area.width + 50.0) / one_percent;
    assert!((right.percent_at(corner(area.right() + 50.0)) - wider).abs() < 0.01);
    assert!((left.percent_at(corner(area.x - 50.0)) - wider).abs() < 0.01);
    assert!(right.percent_at(corner(-5000.0)) > 0.0);
    let middle = corner(area.x + area.width / 2.0);
    assert!(layout.grab_picture(selection, middle).is_none());
    let text = Selection::at(at(layout.document(), 0, 0));
    assert!(layout.grab_picture(text, corner(area.right())).is_none());
}
