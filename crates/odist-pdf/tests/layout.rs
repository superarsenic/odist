#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

#[path = "support/chapter.rs"]
mod chapter;
#[path = "pdf/reader.rs"]
#[allow(dead_code)]
mod reader;

use chapter::Chapter;
use odist_core::{
    Content, Document, DocumentParts, Id, InlineObject, ListItem, ListKind, MarkRun, Marks, Node,
    NodeKind, PageSetup, Position, Selection, StyleRef, Text, attribute,
};
use odist_layout::{Caret, CaretShape, Overlays};
use odist_pdf::{Compression, Details};
use odist_scene::Bitmap;
use odist_text::synthetic_novel;
use reader::Reader;
use std::sync::Arc;

fn document(nodes: Vec<Node>) -> Document {
    Document::from_parts(DocumentParts::in_order(Id::generate(), nodes)).unwrap()
}

fn read(document: Document, setup: &PageSetup, overlays: Overlays<'_>) -> Reader {
    read_with_pictures(document, setup, overlays, &[])
}

fn read_with_pictures(
    document: Document,
    setup: &PageSetup,
    overlays: Overlays<'_>,
    assets: &[&str],
) -> Reader {
    let mut chapter = Chapter::new(document, setup, odist_layout::NotePlace::default()).unwrap();
    for (shade, asset) in (0..).zip(assets) {
        let bitmap = Bitmap {
            width: 1,
            height: 1,
            rgba: vec![100, 50, shade, 255],
        };
        chapter
            .pictures
            .insert((*asset).to_owned(), Arc::new(bitmap));
    }
    let mut pdf = odist_pdf::Document::with_compression(&Details::default(), Compression::Readable);
    for page in 0..chapter.pages {
        chapter
            .write_page(&mut pdf, page, overlays, |_, _| {})
            .unwrap();
    }
    for bookmark in chapter.bookmarks(0) {
        pdf.add_bookmark(bookmark);
    }
    Reader::new(&pdf.finish().unwrap().bytes)
}

fn without_spaces(text: &str) -> String {
    text.split_whitespace().collect()
}

#[test]
fn a_laid_out_chapter_becomes_pages_with_its_text_and_headings() {
    let paragraphs = synthetic_novel(1_500, 3);
    let mut nodes = vec![Node::paragraph(Text::plain("Opening")).styled(StyleRef::Heading(1))];
    nodes.extend(
        paragraphs
            .iter()
            .map(|text| Node::paragraph(Text::plain(text))),
    );
    nodes.push(Node::paragraph(Text::plain("Ending")).styled(StyleRef::Heading(2)));
    let setup = PageSetup {
        page_numbers: false,
        ..PageSetup::default()
    };
    let pdf = read(document(nodes), &setup, Overlays::default());
    let pages = pdf.pages();
    assert!(pages.len() > 2);
    for &page in &pages {
        assert!(
            pdf.object(page)
                .contains("/MediaBox[0 0 595.2756 841.8898]")
        );
    }
    let shown: String = (0..pages.len()).map(|page| pdf.text(page)).collect();
    let wanted = format!("Opening{}Ending", paragraphs.concat());
    assert_eq!(without_spaces(&shown), without_spaces(&wanted));
    let ending = pdf.with("/Title(Ending)").pop().unwrap();
    let id = reader::reference_after(&ending, "/Dest ").unwrap();
    let last = pages[pages.len() - 1];
    assert!(pdf.object(id).contains(&format!("[{last} 0 R")));
}

#[test]
fn a_marker_is_read_before_its_paragraph() {
    let item = |text: &str, kind: ListKind| {
        let node = Node::paragraph(Text::plain(text));
        let list = ListItem::new(kind, 0).to_attribute();
        let attributes = node.attributes.with(attribute::LIST, Some(list));
        Node { attributes, ..node }
    };
    let nodes = vec![
        item("Led", ListKind::Bullet),
        item("Built", ListKind::Number),
    ];
    let setup = PageSetup {
        page_numbers: false,
        ..PageSetup::default()
    };
    let pdf = read(document(nodes), &setup, Overlays::default());
    assert_eq!(without_spaces(&pdf.text(0)), "•Led1.Built");
}

#[test]
fn page_numbers_are_printed_in_their_own_colour() {
    let nodes = vec![Node::paragraph(Text::plain("text"))];
    let setup = PageSetup {
        page_numbers: true,
        number_first_page: true,
        first_page_number: 7,
        ..PageSetup::default()
    };
    let pdf = read(document(nodes), &setup, Overlays::default());
    assert_eq!(pdf.text(0), "text7");
}

#[test]
fn caret_selection_matches_and_guides_are_not_printed() {
    let table = Node::container(NodeKind::Table);
    let row = Node::container(NodeKind::Row).inside(table.id);
    let cell = Node::container(NodeKind::Cell).inside(row.id);
    let inside = Node::paragraph(Text::plain("cell")).inside(cell.id);
    let text = Node::paragraph(Text::plain("text"));
    let (start, end) = (Position::new(text.id, 0), Position::new(text.id, 4));
    let document = document(vec![table, row, cell, inside, text]);
    let plain = read(document.clone(), &PageSetup::default(), Overlays::default());
    let matches = |_| vec![odist_core::CharOffset(0)..odist_core::CharOffset(2)];
    let busy = Overlays {
        whole_cells: true,
        selection: Some(Selection {
            anchor: start,
            caret: end,
        }),
        caret: Some(Caret {
            position: end,
            shape: CaretShape::Block,
            thickness: 2.0,
        }),
        matches: Some(&matches),
        unknown_words: Some(&matches),
        table_guides: true,
        in_full_color: None,
    };
    let shown = read(document, &PageSetup::default(), busy);
    assert_eq!(shown.operators(0), plain.operators(0));
    assert!(plain.operators(0).contains(" f "));
}

#[test]
fn links_in_the_text_lead_to_their_addresses() {
    let marks = Marks {
        link: Some("https://example.org".into()),
        ..Marks::default()
    };
    let runs = vec![
        MarkRun {
            length: 4,
            marks: Marks::default(),
        },
        MarkRun { length: 4, marks },
    ];
    let text = Text::from_runs("see here", runs).unwrap();
    let pdf = read(
        document(vec![Node::paragraph(text)]),
        &PageSetup::default(),
        Overlays::default(),
    );
    let links = pdf.with("/Subtype/Link");
    assert_eq!(links.len(), 1);
    assert!(links[0].contains("/URI(https://example.org)"));
    let left = reader::number_after(&links[0], "/Rect[");
    let margin = PageSetup::default().in_points().margins.left as f32;
    assert!((margin + 10.0..margin + 60.0).contains(&left), "{left}");
}

#[test]
fn pictures_of_a_chapter_reach_its_pdf_and_a_lost_one_says_so() {
    let fields = |asset: &str| {
        serde_json::json!({
            "asset": asset, "pixelWidth": 300, "pixelHeight": 200,
        })
    };
    let own_line = |asset: &str| {
        let node = Node::new(NodeKind::Image, Content::Leaf);
        let entries = fields(asset).as_object().unwrap().clone();
        Node {
            attributes: entries.into_iter().collect(),
            ..node
        }
    };
    let mark = Marks {
        object: Some(Arc::new(InlineObject {
            kind: "odist.core/image".into(),
            data: fields("small"),
        })),
        ..Marks::default()
    };
    let in_text = Node::paragraph(Text::marked("\u{FFFC}", mark));
    let nodes = vec![own_line("large"), in_text, own_line("lost")];
    let setup = PageSetup {
        page_numbers: false,
        ..PageSetup::default()
    };
    let pdf = read_with_pictures(
        document(nodes),
        &setup,
        Overlays::default(),
        &["large", "small"],
    );
    assert_eq!(pdf.with("/Subtype/Image").len(), 2);
    assert_eq!(pdf.operators(0).matches(" Do").count(), 2);
    assert_eq!(pdf.text(0), "This image is missing or damaged");
}

#[test]
fn a_horizontal_line_is_drawn_on_its_page() {
    let setup = PageSetup {
        page_numbers: false,
        ..PageSetup::default()
    };
    let shapes = |nodes: Vec<Node>| {
        let pdf = read(document(nodes), &setup, Overlays::default());
        pdf.operators(0).matches(" f ").count()
    };
    let words = |text: &str| Node::paragraph(Text::plain(text));
    let without = shapes(vec![words("one"), words("two")]);
    let with = shapes(vec![words("one"), Node::horizontal_line(), words("two")]);
    assert_eq!(with, without + 1);
}
