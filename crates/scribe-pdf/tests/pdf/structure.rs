use crate::reader::{Reader, reference_after};
use crate::support::{PAPER, SHEET, frame_of, page, readable_document, runs};
use scribe_pdf::{
    Bookmark, Compression, Date, Details, Document, Link, LinkTarget, Page, PageSize, PdfError,
    Place,
};
use scribe_scene::{Frame, Rectangle};

fn details() -> Details {
    Details {
        title: "Tïtle".to_owned(),
        authors: vec!["A".to_owned(), String::new(), "B".to_owned()],
        language: Some("fi".to_owned()),
        created: None,
    }
}

fn place(page: usize, points_from_top: f32) -> Place {
    Place {
        page,
        points_from_top,
    }
}

fn bookmark(title: &str, level: usize, place: Place) -> Bookmark {
    Bookmark {
        title: title.to_owned(),
        level,
        place,
    }
}

fn with_pages(document: &mut Document, count: usize) {
    let frame = Frame::new(12.5);
    for _ in 0..count {
        document.add_page(&page(&frame)).unwrap();
    }
}

#[test]
fn a_page_has_exactly_the_size_of_the_paper() {
    let mut document = readable_document();
    let frame = Frame::new(1.0);
    document
        .add_page(&Page {
            size: PageSize {
                width: 595.275_590_551,
                height: 841.889_763_78,
            },
            ..page(&frame)
        })
        .unwrap();
    assert_eq!(document.page_count(), 1);
    let pdf = Reader::new(&document.finish().unwrap().bytes);
    let page = pdf.object(pdf.pages()[0]);
    assert!(page.contains("/MediaBox[0 0 595.2756 841.8898]"), "{page}");
}

#[test]
fn impossible_paper_and_an_empty_document_are_refused() {
    let frame = Frame::new(1.0);
    for (width, height) in [(0.0, 10.0), (10.0, f64::NAN), (20_000.0, 10.0), (-5.0, 5.0)] {
        let refused = readable_document().add_page(&Page {
            size: PageSize { width, height },
            ..page(&frame)
        });
        assert!(matches!(refused, Err(PdfError::PageSize { .. })));
    }
    let flat = readable_document().add_page(&Page {
        area: Rectangle {
            width: 0.0,
            ..SHEET
        },
        ..page(&frame)
    });
    assert!(matches!(flat, Err(PdfError::PageSize { .. })));
    assert_eq!(readable_document().finish(), Err(PdfError::NoPages));
}

#[test]
fn title_authors_and_language_are_written() {
    let mut document = Document::with_compression(&details(), Compression::Readable);
    with_pages(&mut document, 1);
    let pdf = Reader::new(&document.finish().unwrap().bytes);
    let info = pdf.object(reference_after(pdf.trailer(), "/Info ").unwrap());
    assert!(info.contains("/Producer(scribe)"), "{info}");
    assert!(info.contains("/Author(A, B)"), "{info}");
    assert!(info.contains("/Title"), "{info}");
    assert!(!info.contains("Date"), "{info}");
    let catalog = pdf.object(reference_after(pdf.trailer(), "/Root ").unwrap());
    assert!(catalog.contains("/Lang(fi)"), "{catalog}");
}

#[test]
fn a_date_is_written_only_when_it_is_given() {
    let mut document = readable_document();
    document.set_details(&Details {
        created: Some(Date {
            year: 2026,
            month: 3,
            day: 4,
            hour: 5,
            minute: 6,
            second: 7,
            minutes_from_utc: -150,
        }),
        ..details()
    });
    with_pages(&mut document, 1);
    let pdf = Reader::new(&document.finish().unwrap().bytes);
    let info = pdf.object(reference_after(pdf.trailer(), "/Info ").unwrap());
    assert!(
        info.contains("/CreationDate(D:20260304050607-02'30)"),
        "{info}"
    );
}

#[test]
fn the_outline_nests_headings_by_level() {
    let mut document = readable_document();
    with_pages(&mut document, 2);
    for entry in [
        bookmark("A", 1, place(0, 0.0)),
        bookmark("B", 3, place(1, 50.0)),
        bookmark("C", 2, place(1, 0.0)),
        bookmark("D", 1, place(9, f32::NAN)),
    ] {
        document.add_bookmark(entry);
    }
    let pdf = Reader::new(&document.finish().unwrap().bytes);
    let entry = |title: &str| pdf.with(&format!("/Title({title})")).pop().unwrap();
    let (first, second, third, last) = (entry("A"), entry("B"), entry("C"), entry("D"));
    assert!(first.contains("/Count 2") && first.contains("/Next ") && !first.contains("/Prev "));
    assert!(second.contains("/Next ") && !second.contains("/First "));
    assert!(third.contains("/Prev ") && !third.contains("/Next "));
    assert!(last.contains("/Prev ") && !last.contains("/First "));
    let destination = |entry: &str| pdf.object(reference_after(entry, "/Dest ").unwrap());
    let pages = pdf.pages();
    let wanted = format!("[{} 0 R/XYZ 0 {} 0]", pages[1], PAPER.height - 50.0);
    assert!(
        destination(&second).contains(&wanted),
        "{}",
        destination(&second)
    );
    assert!(destination(&last).contains(&format!("[{} 0 R", pages[1])));
}

#[test]
fn deeply_nested_headings_stay_bounded() {
    let mut document = readable_document();
    with_pages(&mut document, 1);
    for level in 0..50_000 {
        document.add_bookmark(bookmark("x", level, place(0, 0.0)));
    }
    assert!(document.finish().is_ok());
}

#[test]
fn links_lead_to_addresses_and_to_places_in_the_document() {
    let area = Rectangle::new(120.0, 70.0, 40.0, 20.0);
    let link = |target| Link {
        areas: vec![area, Rectangle::new(900.0, 0.0, 5.0, 5.0)],
        target,
    };
    let links = [
        link(LinkTarget::Address("https://a.b/c d".to_owned())),
        link(LinkTarget::Address("javascript:alert(1)".to_owned())),
        link(LinkTarget::Place(place(1, 20.0))),
    ];
    let frame = Frame::new(1.0);
    let mut document = readable_document();
    let linked = Page {
        links: &links,
        ..page(&frame)
    };
    document.add_page(&linked).unwrap();
    let mut alone = readable_document();
    alone.add_page(&linked).unwrap();
    assert_eq!(
        alone.finish(),
        Err(PdfError::NoSuchPage { page: 2, pages: 1 })
    );
    with_pages(&mut document, 1);
    let pdf = Reader::new(&document.finish().unwrap().bytes);
    let written = pdf.with("/Subtype/Link");
    assert_eq!(written.len(), 2);
    assert!(
        written[0].contains("/URI(https://a.b/c%20d)"),
        "{}",
        written[0]
    );
    assert!(
        written[0].contains("/Rect[15 420 45 435]"),
        "{}",
        written[0]
    );
    let destination = pdf.object(reference_after(&written[1], "/Dest ").unwrap());
    assert!(
        destination.contains(&format!("[{} 0 R", pdf.pages()[1])),
        "{destination}"
    );
}

#[test]
fn the_same_input_makes_the_same_file() {
    let file = |compression| {
        let mut document = Document::with_compression(&details(), compression);
        let frame = frame_of(runs("Same office 😀 שלום 🚀"));
        for _ in 0..3 {
            document.add_page(&page(&frame)).unwrap();
        }
        document.add_bookmark(bookmark("A", 1, place(0, 0.0)));
        document.finish().unwrap().bytes
    };
    let packed = file(Compression::Packed);
    assert!(packed == file(Compression::Packed));
    let readable = file(Compression::Readable);
    assert!(readable == file(Compression::Readable));
    assert!(packed.len() < readable.len());
}

#[test]
fn a_reader_shows_the_outline_and_the_title_when_there_are_any() {
    let catalog = |title: &str, language: &str, has_outline: bool| {
        let details = Details {
            title: title.to_owned(),
            language: Some(language.to_owned()),
            ..Details::default()
        };
        let mut document = Document::new(&Details::default());
        document.set_details(&details);
        with_pages(&mut document, 1);
        if has_outline {
            document.add_bookmark(bookmark("A", 1, place(0, 0.0)));
        }
        let pdf = Reader::new(&document.finish().unwrap().bytes);
        assert_eq!(pdf.pages().len(), 1);
        assert_eq!(pdf.with("/Title(A)").len(), usize::from(has_outline));
        assert!(pdf.trailer().contains("/Info ") && pdf.trailer().contains("/ID["));
        pdf.object(reference_after(pdf.trailer(), "/Root ").unwrap())
    };
    const OUTLINE: &str = "/PageMode/UseOutlines";
    const TITLE: &str = "/ViewerPreferences<</DisplayDocTitle true>>";
    for language in ["fi", "x>>\nendobj\n\n", "/PageMode (", "\\)>>"] {
        let both = catalog("T", language, true);
        assert!(
            both.contains("/Outlines ") && both.contains("/Lang"),
            "{both}"
        );
        let is_added = both.contains(OUTLINE) && both.contains(TITLE);
        assert_eq!(is_added, !language.contains("/PageMode"), "{both}");
    }
    let titled = catalog("T", "", false);
    assert!(titled.contains(TITLE) && !titled.contains(OUTLINE));
    let untitled = catalog(" ", "", true);
    assert!(untitled.contains(OUTLINE) && !untitled.contains(TITLE));
    assert!(!catalog("", "", false).contains("Mode"));
}
