#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

#[path = "support/chapter.rs"]
mod chapter;
#[path = "pdf/reader.rs"]
#[allow(dead_code)]
mod reader;

use chapter::Chapter;
use reader::Reader;
use scribe_core::{
    Document, DocumentParts, Id, MarkRun, Marks, Node, NodeKind, PageSetup, Position, Selection,
    StyleRef, Text,
};
use scribe_layout::{Caret, CaretShape, Overlays};
use scribe_pdf::{Compression, Details};
use scribe_text::synthetic_novel;

fn document(nodes: Vec<Node>) -> Document {
    Document::from_parts(DocumentParts::in_order(Id::generate(), nodes)).unwrap()
}

fn read(document: Document, setup: &PageSetup, overlays: Overlays<'_>) -> Reader {
    let mut chapter = Chapter::new(document, setup).unwrap();
    let mut pdf =
        scribe_pdf::Document::with_compression(&Details::default(), Compression::Readable);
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
    let matches = |_| vec![scribe_core::CharOffset(0)..scribe_core::CharOffset(2)];
    let busy = Overlays {
        selection: Some(Selection {
            anchor: start,
            caret: end,
        }),
        caret: Some(Caret {
            position: end,
            shape: CaretShape::Block,
        }),
        matches: Some(&matches),
        table_guides: true,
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
