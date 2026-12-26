use crate::page::Page;
use crate::sample::{build, comment, container, paragraph};
use scribe_core::edit::{self, is_followed_by_body};
use scribe_core::style::BoxStyleRef;
use scribe_core::{
    Alignment, AnnotationRole, BlockPicture, CharOffset, Content, Document, IMAGE_OBJECT,
    InlineObject, Look, Marks, Node, NodeKind, ParagraphBreak, Picture, Position, Selection,
    StyleRef, Text, TextPicture, Transaction, attribute,
};
use serde_json::json;
use std::sync::Arc;

fn picture(letter: &str) -> Picture {
    Picture {
        asset: letter.repeat(64),
        pixel_width: 640,
        pixel_height: 480,
        description: String::new(),
    }
}

pub fn own_line(choice: u32) -> BlockPicture {
    BlockPicture {
        width_percent: (!choice.is_multiple_of(3)).then_some(10 + (choice % 90) as u16),
        ..BlockPicture::new(picture(if choice.is_multiple_of(2) { "a" } else { "b" }))
    }
}

pub fn in_text(choice: u32) -> TextPicture {
    TextPicture {
        height_percent: if choice.is_multiple_of(2) { 100 } else { 200 },
        is_centered: choice.is_multiple_of(3),
        ..TextPicture::new(picture(if choice.is_multiple_of(5) { "a" } else { "b" }))
    }
}

fn usual() -> BlockPicture {
    BlockPicture::new(picture("a"))
}

fn icon() -> TextPicture {
    TextPicture::new(picture("a"))
}

fn page(nodes: Vec<Node>) -> Page {
    build(nodes).unwrap().into()
}

fn shape(page: &Page) -> String {
    let shown = |node: &Node| match node.text() {
        Some(text) => format!("({})", text.as_str().replace('\u{fffc}', "*")),
        None => "[image]".to_owned(),
    };
    page.document.blocks().map(|node| shown(node)).collect()
}

fn placed(selection: Selection, count: usize) -> impl Fn(&Document) -> Transaction {
    let pictures = vec![usual(); count];
    move |document| edit::insert_pictures(document, selection, &pictures, &is_followed_by_body)
}

fn placed_in_text(
    selection: Selection,
    count: usize,
    marks: Marks,
) -> impl Fn(&Document) -> Transaction {
    let pictures = vec![icon(); count];
    move |document| edit::insert_pictures_in_text(document, selection, &pictures, &marks)
}

fn into_text(selection: Selection) -> impl Fn(&Document) -> Transaction {
    move |document| edit::move_picture_into_text(document, selection)
}

fn onto_own_line(selection: Selection) -> impl Fn(&Document) -> Transaction {
    move |document| edit::move_picture_onto_own_line(document, selection, &is_followed_by_body)
}

fn bold() -> Marks {
    Marks::of(Look::BOLD)
}

#[test]
fn a_picture_keeps_its_properties_and_those_of_newer_versions() {
    let wide = BlockPicture {
        picture: Picture {
            description: "A \"red\"\n dragon \\ é🐉".into(),
            ..picture("a")
        },
        width_percent: Some(60),
    };
    let node = wide.to_node();
    assert_eq!(BlockPicture::of(&node), Some(wide));
    let node = Node {
        attributes: node.attributes.with("crop", Some(json!([1, 2]))),
        ..node
    };
    let mut page = page(vec![node]);
    let narrow = BlockPicture {
        width_percent: Some(20),
        ..usual()
    };
    let (caret, id) = (page.caret(0, 0), page.block(0).id);
    page.change(|document| edit::set_picture(document, caret, id, &narrow));
    assert_eq!(BlockPicture::of(page.block(0)), Some(narrow));
    assert_eq!(page.block(0).attributes.get("crop"), Some(&json!([1, 2])));
    assert_eq!(page.block(0).attributes.get("description"), None);
}

#[test]
fn a_picture_in_the_text_keeps_its_properties_and_those_of_newer_versions() {
    let centered = TextPicture {
        height_percent: 150,
        is_centered: true,
        ..icon()
    };
    let mut newer = centered.to_object();
    assert_eq!(TextPicture::of(&newer), Some(centered.clone()));
    newer.data["glow"] = json!([1, 2]);
    let changed = TextPicture {
        is_centered: false,
        ..centered
    };
    let stored = changed.changing(&newer);
    assert_eq!(TextPicture::of(&stored), Some(changed));
    assert_eq!(stored.data["glow"], json!([1, 2]));
    assert_eq!(stored.data.get("position"), None);
}

#[test]
fn damaged_data_is_not_a_picture_that_can_be_shown() {
    let id = "a".repeat(64);
    for data in [
        json!({ "asset": "../../secret", "pixelWidth": 4, "pixelHeight": 2 }),
        json!({ "asset": id, "pixelWidth": 0, "pixelHeight": 2 }),
        json!({ "asset": id, "pixelWidth": -5, "pixelHeight": 2 }),
        json!({ "asset": id, "pixelWidth": 99_999_999_999_u64, "pixelHeight": 2 }),
        json!({}),
    ] {
        let fields = data.as_object().unwrap().clone();
        let node = Node {
            attributes: fields.into_iter().collect(),
            ..Node::new(NodeKind::Image, Content::Leaf)
        };
        assert_eq!(BlockPicture::of(&node), None);
        let kind = IMAGE_OBJECT.into();
        assert_eq!(TextPicture::of(&InlineObject { kind, data }), None);
    }
    let other = InlineObject {
        kind: "other.maker/thing".into(),
        ..icon().to_object()
    };
    assert_eq!(TextPicture::of(&other), None);
}

#[test]
fn stored_sizes_out_of_range_are_brought_into_it() {
    let sized = |width: serde_json::Value| {
        let node = usual().to_node();
        let attributes = node.attributes.with("width", Some(width));
        BlockPicture::of(&Node { attributes, ..node }).unwrap()
    };
    assert_eq!(sized(json!(400)).width_percent, Some(100));
    assert_eq!(sized(json!(1)).width_percent, Some(5));
    assert_eq!(sized(json!(0)).width_percent, None);
    assert_eq!(sized(json!(-3)).width_percent, None);
    let mut object = icon().to_object();
    object.data["height"] = json!(1_000_000);
    assert_eq!(TextPicture::of(&object).unwrap().height_percent, 4_000);
}

#[test]
fn pictures_stand_on_their_own_line_where_the_caret_is() {
    let page = Page::of(&["one", "two"]);
    let shape_at = |selection, count| shape(&page.after(placed(selection, count)));
    assert_eq!(shape_at(page.caret(0, 0), 1), "[image](one)(two)");
    assert_eq!(shape_at(page.caret(0, 1), 1), "(o)[image](ne)(two)");
    assert_eq!(shape_at(page.caret(0, 3), 1), "(one)[image](two)");
    assert_eq!(shape_at(page.caret(1, 3), 1), "(one)(two)[image]()");
    let two = shape_at(page.caret(0, 1), 2);
    assert_eq!(two, "(o)[image][image](ne)(two)");
    let selected = shape_at(page.between((0, 1), (1, 1)), 1);
    assert_eq!(selected, "(o)[image](wo)");
    let invalid = [BlockPicture::new(picture("z"))];
    let caret = page.caret(0, 0);
    page.assert_unchanged_by(|document| {
        edit::insert_pictures(document, caret, &invalid, &is_followed_by_body)
    });
}

#[test]
fn a_picture_in_an_empty_paragraph_leaves_a_paragraph_to_go_on_in() {
    let mut page = Page::of(&[""]);
    let after = page.change(placed(page.caret(0, 0), 1));
    assert_eq!(shape(&page), "[image]()");
    assert_eq!(after, page.caret(1, 0));
    let after = page.change(placed(page.caret(0, 0), 1));
    assert_eq!(shape(&page), "[image][image]()");
    assert_eq!(after, page.caret(2, 0));
}

#[test]
fn a_page_break_before_the_paragraph_moves_to_the_picture_in_front_of_it() {
    let page = Page::of(&["one", "two"]);
    let start = page.caret(1, 0);
    let page = page
        .after(|document| {
            edit::insert_break(document, start, ParagraphBreak::Page, &is_followed_by_body)
        })
        .after(placed(start, 2));
    assert_eq!(shape(&page), "(one)[image][image](two)");
    let breaks: Vec<_> = page
        .document
        .blocks()
        .map(|node| node.own_break())
        .collect();
    assert_eq!(breaks, [None, Some(ParagraphBreak::Page), None, None]);
}

#[test]
fn backspace_and_delete_remove_a_picture_but_no_text() {
    let page = Page::of(&["one", "two"]);
    let page = page.after(placed(page.caret(0, 3), 1));
    let backward =
        |selection| shape(&page.after(|document| edit::delete_backward(document, selection, 1)));
    let forward =
        |selection| shape(&page.after(|document| edit::delete_forward(document, selection, 1)));
    assert_eq!(backward(page.caret(2, 0)), "(one)(two)");
    assert_eq!(forward(page.caret(0, 3)), "(one)(two)");
    assert_eq!(backward(page.caret(1, 0)), "(one)()(two)");
    assert_eq!(forward(page.caret(1, 0)), "(one)()(two)");
}

#[test]
fn typing_on_a_picture_writes_below_it() {
    let page = page(vec![usual().to_node(), paragraph("two")]);
    let caret = page.caret(0, 0);
    let typed = page.after(|document| edit::insert_text(document, caret, "new"));
    assert_eq!(shape(&typed), "[image](new)(two)");
}

#[test]
fn only_pictures_change_their_size_and_description_and_only_within_limits() {
    let page = page(vec![usual().to_node(), paragraph("two")]);
    let caret = page.caret(0, 0);
    let set = |index: usize, wanted: BlockPicture| {
        let id = page.block(index).id;
        move |document: &Document| edit::set_picture(document, caret, id, &wanted)
    };
    let mut wanted = usual();
    wanted.width_percent = Some(40);
    wanted.picture.description = "A map".into();
    let changed = page.after(set(0, wanted.clone()));
    assert_eq!(BlockPicture::of(changed.block(0)), Some(wanted.clone()));
    page.assert_unchanged_by(set(1, wanted.clone()));
    page.assert_unchanged_by(set(0, usual()));
    wanted.width_percent = Some(400);
    page.assert_unchanged_by(set(0, wanted));
}

#[test]
fn a_caption_goes_below_the_picture_is_placed_like_it_and_is_not_added_twice() {
    let mut page = page(vec![usual().to_node(), paragraph("two")]);
    let start = page.caret(0, 0);
    page.change(|document| edit::set_alignment(document, start, Alignment::Center));
    page.change(|document| edit::add_picture_caption(document, start));
    assert_eq!(shape(&page), "[image]()(two)");
    assert_eq!(page.block(1).style, StyleRef::Caption);
    let alignment = |index: usize| page.block(index).attributes.get(attribute::ALIGNMENT);
    assert!(alignment(1).is_some());
    assert_eq!(alignment(1), alignment(0));
    let again = edit::add_picture_caption(&page.document, start);
    assert!(again.is_empty());
    assert_eq!(again.selection_after, Some(page.caret(1, 0)));
    let on_text = page.caret(2, 0);
    page.assert_unchanged_by(|document| edit::add_picture_caption(document, on_text));
}

#[test]
fn pictures_go_into_table_cells_and_boxes() {
    let plain = Page::of(&[""]);
    let start = plain.caret(0, 0);
    let table = plain.after(|document| edit::insert_table(document, start, 2, 2));
    let boxed = plain.after(|document| edit::toggle_callout(document, start, BoxStyleRef::Note));
    for holder in [table, boxed] {
        let page = holder.after(placed(holder.caret(0, 0), 1));
        assert_eq!(page.block(0).kind, NodeKind::Image);
        assert_eq!(page.block(0).parent, holder.block(0).parent);
        assert_eq!(page.block(1).parent, holder.block(0).parent);
    }
}

#[test]
fn a_copied_picture_keeps_its_properties() {
    let page = page(vec![
        paragraph("one"),
        own_line(7).to_node(),
        paragraph("two"),
    ]);
    let fragment = edit::copy_fragment(&page.document, page.caret(1, 0));
    assert_eq!(fragment.block_count(), 1);
    let copied = BlockPicture::of(fragment.block_at(0).unwrap());
    assert_eq!(copied, Some(own_line(7)));
    let pasted = |selection| {
        shape(&page.after(|document| edit::paste_fragment(document, selection, &fragment)))
    };
    assert_eq!(pasted(page.caret(0, 0)), "[image](one)[image](two)");
    assert_eq!(pasted(page.caret(2, 1)), "(one)[image](t)[image](wo)");
}

#[test]
fn a_picture_in_the_text_takes_the_place_of_one_character() {
    let page = Page::of(&["a sword here"]);
    let none = Marks::default;
    let one = page.after(placed_in_text(page.caret(0, 2), 1, none()));
    assert_eq!(shape(&one), "(a *sword here)");
    let instead = page.after(placed_in_text(page.between((0, 2), (0, 7)), 1, none()));
    assert_eq!(shape(&instead), "(a * here)");
    let mut two = page.clone();
    let after = two.change(placed_in_text(page.caret(0, 0), 2, none()));
    assert_eq!(shape(&two), "(**a sword here)");
    assert_eq!(after, two.caret(0, 2));
    let less = two.after(|document| edit::delete_backward(document, after, 1));
    assert_eq!(shape(&less), "(*a sword here)");
}

#[test]
fn text_typed_beside_a_picture_is_only_text() {
    let page = Page::of(&[""]);
    let page = page.after(placed_in_text(page.caret(0, 0), 1, bold()));
    let behind = page.caret(0, 1);
    assert_eq!(edit::typing_marks(&page.document, behind), bold());
    let typed = page.after(|document| edit::insert_text(document, behind, "x"));
    assert_eq!(shape(&typed), "(*x)");
    assert_eq!(typed.runs(0)[1], (1, bold()));
}

#[test]
fn formatting_changes_the_text_around_a_picture_but_never_removes_it() {
    let page = Page::of(&["ab"]);
    let page = page.after(placed_in_text(page.caret(0, 1), 1, bold()));
    let all = page.whole(0, 0);
    let cleared =
        page.after(|document| edit::change_formatting(document, all, &|_, _| Marks::default()));
    let stands = |page: &Page| page.block(0).picture_in_text(CharOffset(1)) == Some(icon());
    assert!(stands(&cleared));
    let italic = page.after(|document| edit::toggle_look(document, all, Look::ITALIC));
    assert!(stands(&italic));
}

#[test]
fn a_picture_in_the_text_is_found_when_it_is_selected_or_beside_the_caret() {
    let page = Page::of(&["ab"]);
    let page = page.after(placed_in_text(page.caret(0, 1), 1, Marks::default()));
    let found = |selection| edit::picture_in_text_at(&page.document, selection);
    let place = Some(page.at(0, 1));
    assert_eq!(found(page.caret(0, 1)), place);
    assert_eq!(found(page.caret(0, 2)), place);
    assert_eq!(found(page.between((0, 2), (0, 1))), place);
    assert_eq!(found(page.caret(0, 0)), None);
    assert_eq!(found(page.caret(0, 3)), None);
    assert_eq!(found(page.between((0, 0), (0, 2))), None);
    assert_eq!(found(page.between((0, 2), (0, 3))), None);
}

#[test]
fn changing_one_of_two_equal_pictures_leaves_the_other_alone() {
    let page = Page::of(&[""]);
    let page = page.after(placed_in_text(page.caret(0, 0), 2, bold()));
    let start = page.caret(0, 0);
    let larger = TextPicture {
        height_percent: 300,
        ..icon()
    };
    let set = |place: Position, wanted: TextPicture| {
        move |document: &Document| edit::set_picture_in_text(document, start, place, &wanted)
    };
    let changed = page.after(set(page.at(0, 1), larger.clone()));
    let shown = |offset| changed.block(0).picture_in_text(CharOffset(offset));
    assert_eq!((shown(0), shown(1)), (Some(icon()), Some(larger.clone())));
    assert_eq!(changed.runs(0)[1].1.look, Look::BOLD);
    let too_large = TextPicture {
        height_percent: TextPicture::LARGEST_HEIGHT + 1,
        ..larger
    };
    page.assert_unchanged_by(set(page.at(0, 1), too_large));
    page.assert_unchanged_by(set(page.at(0, 2), icon()));
}

#[test]
fn a_picture_moves_between_a_line_of_its_own_and_the_text() {
    let mut described = usual();
    described.picture.description = "sword".into();
    let image = || described.to_node();
    let moved = |nodes, index| {
        let page = page(nodes);
        page.after(into_text(page.caret(index, 0)))
    };
    let middle = moved(vec![paragraph("one"), image(), paragraph("two")], 1);
    assert_eq!(shape(&middle), "(one*)(two)");
    assert_eq!(
        shape(&moved(vec![image(), paragraph("two")], 0)),
        "(*)(two)"
    );
    assert_eq!(shape(&moved(vec![image()], 0)), "(*)");
    let kept_break = image().attributes;
    let page_break = Some(ParagraphBreak::Page.name().into());
    let breaking = Node {
        attributes: kept_break.with(attribute::BREAK, page_break),
        ..image()
    };
    let kept = moved(vec![paragraph("one"), breaking], 1);
    assert_eq!(shape(&kept), "(one)(*)");
    assert_eq!(kept.block(1).own_break(), Some(ParagraphBreak::Page));

    let back = middle.after(onto_own_line(middle.caret(0, 4)));
    assert_eq!(shape(&back), "(one)[image](two)");
    assert_eq!(BlockPicture::of(back.block(1)), Some(described));
    let words = Page::of(&["onetwo"]);
    let words = words.after(placed_in_text(words.caret(0, 3), 1, Marks::default()));
    let parted = words.after(onto_own_line(words.caret(0, 3)));
    assert_eq!(shape(&parted), "(one)[image](two)");
}

#[test]
fn a_comment_goes_along_with_a_moved_picture() {
    let page = Page::of(&["ab"]);
    let page = page.after(placed_in_text(page.caret(0, 1), 1, Marks::default()));
    let on_picture = page.between((0, 1), (0, 2));
    let page = page
        .after(|document| edit::annotate(document, on_picture, &comment(), AnnotationRole::Range));
    let own = page.after(onto_own_line(page.caret(0, 1)));
    assert_eq!(shape(&own), "(a)[image](b)");
    assert_eq!(own.block(1).annotations.iter().count(), 1);
    let back = own.after(into_text(own.caret(1, 0)));
    assert_eq!(back.runs(0)[1].1.annotations.iter().count(), 1);
}

#[test]
fn a_picture_alone_in_a_box_moves_into_text_in_the_box() {
    let callout = container(NodeKind::Callout);
    let page = page(vec![
        usual().to_node().inside(callout.id),
        callout,
        paragraph(""),
    ]);
    let moved = page.after(into_text(page.caret(0, 0)));
    assert_eq!(shape(&moved), "(*)()");
    assert_eq!(moved.block(0).parent, page.block(0).parent);
}

#[test]
fn a_pasted_object_character_without_an_object_is_left_out() {
    let page = Page::of(&["ab"]);
    let caret = page.caret(0, 1);
    let typed = page.after(|document| edit::insert_text(document, caret, "x\u{fffc}y"));
    assert_eq!(typed.texts(), ["axyb"]);
    let object = Some(Arc::new(icon().to_object()));
    let marks = Marks { object, ..bold() };
    assert!(build(vec![Node::paragraph(Text::marked("xy", marks))]).is_err());
}
