#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used)]

mod support;

use scribe_core::{
    Alignment, Document, Id, Node, NodeKind, PageSetup, Position, Selection, StyleRef, attribute,
    edit,
};
use scribe_layout::{Changes, DocumentLayout, Movement, Overlays, PictureState, Sheet};
use scribe_scene::{Bitmap, Fill, Layer, Point, Rectangle, Turn};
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
    layout.picture_area(id).unwrap()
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

fn update_width(layout: &mut DocumentLayout, node: Id, width: u32) {
    let document = layout.document();
    let from = document
        .node(node)
        .unwrap()
        .attributes
        .get("width")
        .cloned();
    let change = scribe_core::Transaction::new(vec![scribe_core::Operation::SetAttribute {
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
        let mut layout = finished(nodes, sheet);
        let across = area_at(&mut layout, block);
        assert_near(f64::from(across.width / across.height), 420.0 / 240.0, 0.01);
        let cell = layout.document().node(id_at(&layout, block)).unwrap();
        let cell = layout.cell_areas(cell.parent.unwrap())[0];
        assert!(across.x > cell.x && across.right() < cell.right());
        assert!(across.y > cell.y && across.bottom() < cell.bottom());
        for (direction, turn) in [("up", Turn::Up), ("down", Turn::Down)] {
            let (nodes, block) = picture_in_cell(&[(attribute::TEXT_DIRECTION, direction)]);
            let mut layout = finished(nodes, sheet);
            let area = area_at(&mut layout, block);
            assert_near(f64::from(area.height / area.width), 420.0 / 240.0, 0.01);
            assert!(area.height > 40.0);
            let cell = layout.document().node(id_at(&layout, block)).unwrap();
            let cell = layout.cell_areas(cell.parent.unwrap())[0];
            assert!(area.x > cell.x && area.right() < cell.right());
            assert!(area.y > cell.y && area.bottom() < cell.bottom());
            let ready = bitmap();
            let picture_of = |_: &str| PictureState::Ready(ready.clone());
            let overlays = Overlays {
                pictures: Some(&picture_of),
                ..Overlays::default()
            };
            let frame = frame_with(&layout, overlays, 1.0);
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
fn a_picture_is_drawn_with_its_bitmap_on_whole_pixels() {
    let layout = finished(vec![picture((401, 200))], Sheet::endless(WIDTH));
    let ready = bitmap();
    let picture_of = |asset: &str| {
        assert_eq!(asset, ASSET);
        PictureState::Ready(ready.clone())
    };
    let overlays = Overlays {
        pictures: Some(&picture_of),
        ..Overlays::default()
    };
    let frame = frame_with(&layout, overlays, 1.5);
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
    let overlays = Overlays {
        pictures: Some(&picture_of),
        ..Overlays::default()
    };
    let text_of = |layout: &DocumentLayout| {
        let missing = frame_with(layout, overlays, 1.0);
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
    assert_eq!(layout.picture_at(Point { x: 390.0, y }), Some(id));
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
    let overlays = Overlays {
        pictures: Some(&picture_of),
        ..Overlays::default()
    };
    let shown = frame_with(&layout, overlays, 1.0);
    assert_eq!(shown.layer(Layer::RepeatedRows).pictures.len(), 1);
}

#[test]
fn a_picture_without_a_size_takes_one_line() {
    let broken = Node::new(NodeKind::Image, scribe_core::Content::Leaf);
    let mut layout = finished(vec![broken, plain("after")], pages());
    let id = id_at(&layout, 0);
    assert_eq!(layout.picture_area(id), None);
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
