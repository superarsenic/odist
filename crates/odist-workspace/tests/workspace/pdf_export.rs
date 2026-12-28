use crate::folder::Folder;
use crate::path;
use crate::reader::{self, Reader};
use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use odist_core::edit;
use odist_core::style::Styles;
use odist_core::{
    Document, DocumentParts, Id, MarkRun, Marks, Node, NotePlace, Operation, PageNumberPosition,
    PageSetup, Position, RunningText, RunningTexts, Selection, StyleRef, StyleSheet, Text,
    Transaction,
};
use odist_interchange::{Asset, Assets, Picture};
use odist_pdf::{Cancel, Compression, Details, ExportError, Filled, Progress};
use odist_text::{Typesetter, synthetic_novel};
use odist_workspace::{
    ChapterContents, ExportPlan, ExportScope, MissingPicture, PdfExport, PdfExportError, PdfLook,
    PdfPlan, ProjectPath, ProjectPlace, export_pdf,
};
use serde_json::json;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::io::Cursor;
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Weak};

type Book = BTreeMap<ProjectPath, Document>;

fn document(nodes: Vec<Node>) -> Document {
    Document::from_parts(DocumentParts::in_order(Id::generate(), nodes)).unwrap()
}

fn text(text: &str) -> Node {
    Node::paragraph(Text::plain(text))
}

fn heading(title: &str, level: u8) -> Node {
    text(title).styled(StyleRef::Heading(level))
}

fn with_details(document: &Document, details: &[(&str, &str)]) -> Document {
    let details = details.iter().map(|(name, value)| Operation::SetDetail {
        name: (*name).into(),
        from: None,
        to: Some(json!(value)),
    });
    document
        .apply(&Transaction::new(details.collect()))
        .unwrap()
}

fn book(chapters: Vec<(&str, Document)>) -> Book {
    let chapters = chapters.into_iter();
    chapters
        .map(|(name, document)| (path(&format!("{name}.odist")), document))
        .collect()
}

fn plan_of(book: &Book) -> PdfPlan {
    let mut plan = ExportPlan::default();
    let chapters = book.keys().cloned().collect();
    plan.begin(Path::new("docs"), chapters, None, ExportScope::Project);
    plan.pdf_plan()
}

fn look(setup: PageSetup) -> PdfLook {
    PdfLook {
        setup,
        styles: StyleSheet::default().resolved().clone(),
        typesetter: Typesetter::with_bundled_fonts(),
        language: None,
        created: None,
    }
}

fn reading(book: &Book) -> impl FnMut(&ProjectPath) -> Result<ChapterContents, String> + use<> {
    reading_with(book, Assets::new())
}

fn reading_with(
    book: &Book,
    assets: Assets,
) -> impl FnMut(&ProjectPath) -> Result<ChapterContents, String> + use<> {
    let book = book.clone();
    move |chapter| {
        let document = book.get(chapter).cloned();
        document
            .map(|document| ChapterContents {
                had_changes: false,
                document,
                assets: assets.clone(),
            })
            .ok_or_else(|| "gone".to_owned())
    }
}

fn read_with(plan: PdfPlan, look: PdfLook, book: &Book) -> Reader {
    filled(PdfExport::new(plan, look, reading(book))).0
}

fn filled<R>(mut export: PdfExport<R>) -> (Reader, Vec<MissingPicture>)
where
    R: FnMut(&ProjectPath) -> Result<ChapterContents, String>,
{
    let mut pdf = odist_pdf::Document::with_compression(&Details::default(), Compression::Readable);
    while export.fill(&mut pdf).unwrap() == Filled::Partly {}
    let missing = export.missing_pictures().to_vec();
    (Reader::new(&pdf.finish().unwrap().bytes), missing)
}

fn read_with_assets(book: &Book, assets: Assets) -> (Reader, Vec<MissingPicture>) {
    let look = look(PageSetup::default());
    filled(PdfExport::new(
        plan_of(book),
        look,
        reading_with(book, assets),
    ))
}

fn read(book: &Book, setup: PageSetup) -> Reader {
    read_with(plan_of(book), look(setup), book)
}

fn page_of(pdf: &Reader, title: &str) -> usize {
    let entry = pdf.with(&format!("/Title({title})")).pop().unwrap();
    let target = pdf.object(reader::reference_after(&entry, "/Dest ").unwrap());
    let pages = pdf.pages();
    let is_target = |page: &usize| target.contains(&format!("[{page} 0 R"));
    pages.iter().position(is_target).unwrap()
}

fn linked(address: &str) -> Node {
    let marks = Marks {
        link: Some(address.into()),
        ..Marks::default()
    };
    Node::paragraph(Text::from_runs("here", vec![MarkRun { length: 4, marks }]).unwrap())
}

fn link_places(pdf: &Reader) -> Vec<(usize, usize, f32)> {
    let pages = pdf.pages();
    let mut places = Vec::new();
    for (from, page) in pages.iter().enumerate() {
        let Some(annotations) = pdf
            .object(*page)
            .split_once("/Annots[")
            .map(|(_, rest)| rest.split_once(']').unwrap().0.to_owned())
        else {
            continue;
        };
        for id in annotations
            .split(" 0 R")
            .filter_map(|id| id.trim().parse().ok())
        {
            let link = pdf.object(id);
            let target = pdf.object(reader::reference_after(&link, "/Dest ").unwrap());
            let to = pages
                .iter()
                .position(|page| target.contains(&format!("[{page} 0 R")))
                .unwrap();
            let height = reader::after(&target, "/XYZ ").split(' ').nth(1).unwrap();
            places.push((from, to, 841.8898 - height.parse::<f32>().unwrap()));
        }
    }
    places
}

fn picture(asset: &Asset, description: &str) -> Node {
    let picture = Picture {
        asset: asset.id(),
        pixel_width: 40,
        pixel_height: 30,
        description: description.into(),
    };
    picture.to_block()
}

fn image(format: ImageFormat, media_type: &str, shade: u8) -> Asset {
    let mut bytes = Cursor::new(Vec::new());
    let pixels = RgbImage::from_pixel(40, 30, Rgb([shade, 90, 30]));
    DynamicImage::from(pixels)
        .write_to(&mut bytes, format)
        .unwrap();
    Asset::image(media_type, &bytes.into_inner()).unwrap()
}

fn png(shade: u8) -> Asset {
    image(ImageFormat::Png, "image/png", shade)
}

fn jpeg(shade: u8) -> Asset {
    image(ImageFormat::Jpeg, "image/jpeg", shade)
}

fn assets<const COUNT: usize>(list: [&Asset; COUNT]) -> Assets {
    list.map(|asset| (asset.id(), asset.clone())).into()
}

fn long_text(words: usize) -> Vec<Node> {
    synthetic_novel(words, 3)
        .iter()
        .map(|line| text(line))
        .collect()
}

#[test]
fn a_chapter_becomes_a_pdf_with_its_title_language_and_headings() {
    let one = document(vec![heading("Opening", 1), text("The harbour was quiet.")]);
    let book = book(vec![("One", one)]);
    let look = PdfLook {
        language: Some("en-GB".into()),
        ..look(PageSetup::default())
    };
    let pdf = read_with(plan_of(&book), look, &book);
    let pages = pdf.pages();
    assert_eq!(pages.len(), 1);
    assert!(
        pdf.object(pages[0])
            .contains("/MediaBox[0 0 595.2756 841.8898]")
    );
    assert_eq!(pdf.with("/Title(One)").len(), 1);
    assert_eq!(pdf.with("/Title(Opening)").len(), 1);
    assert_eq!(pdf.with("/Lang(en-GB)").len(), 1);
    assert_eq!(pdf.text(0), "OpeningThe harbour was quiet.1");
}

#[test]
fn a_project_is_one_pdf_in_chapter_order_with_page_numbers_that_go_on() {
    let mut first = long_text(1_200);
    first.push(heading("Late", 2));
    let book = book(vec![
        ("a first", document(first)),
        (
            "b second",
            document(vec![heading("Next", 1), text("later")]),
        ),
    ]);
    let setup = PageSetup {
        first_page_number: 7,
        number_first_page: false,
        pageless: true,
        ..PageSetup::default()
    };
    let pdf = read(&book, setup);
    let last = pdf.pages().len() - 1;
    assert!(last > 1);
    assert!(pdf.text(1).ends_with('8'));
    assert_eq!(pdf.text(last), format!("Nextlater{}", 7 + last));
    assert!(!pdf.text(0).ends_with('7'));
    assert_eq!(pdf.with("/Title(docs)").len(), 1);
    assert_eq!(page_of(&pdf, "a first"), 0);
    assert_eq!(page_of(&pdf, "Late"), last - 1);
    assert_eq!(page_of(&pdf, "b second"), last);
    assert_eq!(page_of(&pdf, "Next"), last);
    let chapter = pdf.with("/Title(b second)").pop().unwrap();
    let heading = reader::reference_after(&chapter, "/First ").unwrap();
    assert!(pdf.object(heading).contains("/Title(Next)"));
}

fn with_footnote(document: &Document, words: &str) -> Document {
    let first = document.first_block().unwrap().id;
    let mark = Selection::at(Position::new(first, 0));
    let marking = edit::insert_footnote(document, mark, &Marks::default());
    let marked = document.apply(&marking).unwrap();
    let note = marking.selection_after.unwrap();
    marked
        .apply(&edit::insert_text(&marked, note, words))
        .unwrap()
}

#[test]
fn footnotes_stand_at_the_end_or_on_the_page_of_their_mark() {
    let one = with_footnote(&document(long_text(1_200)), "zzremark");
    let book = book(vec![("One", one)]);
    for (note_place, is_on_first_page) in [
        (NotePlace::EndOfChapter, false),
        (NotePlace::FootOfPage, true),
    ] {
        let setup = PageSetup {
            note_place,
            ..PageSetup::default()
        };
        let pdf = read(&book, setup);
        let last = pdf.pages().len() - 1;
        assert!(last > 0);
        assert_eq!(pdf.text(0).contains("zzremark"), is_on_first_page);
        assert_eq!(pdf.text(last).contains("zzremark"), !is_on_first_page);
    }
}

#[test]
fn chapters_follow_the_plan_and_not_the_alphabet() {
    let book = book(vec![
        ("a", document(vec![text("alpha")])),
        ("b", document(vec![text("beta")])),
    ]);
    let plan = PdfPlan {
        chapters: vec![path("b.odist"), path("a.odist")],
        ..plan_of(&book)
    };
    let pdf = read_with(plan, look(PageSetup::default()), &book);
    assert_eq!([pdf.text(0), pdf.text(1)], ["beta1", "alpha2"]);
}

#[test]
fn headings_of_own_styles_and_without_text_are_in_the_outline() {
    let own = StyleRef::Custom(Id::generate());
    let mut styles = Styles::default();
    assert!(
        styles
            .paragraphs
            .add(own, "Scene", Some(StyleRef::Heading(2)))
    );
    let one = document(vec![
        text("Tower").styled(own),
        heading(" \u{2028}", 1),
        text("no heading"),
    ]);
    let book = book(vec![("One", one)]);
    let look = PdfLook {
        styles: StyleSheet::new(styles).resolved().clone(),
        ..look(PageSetup::default())
    };
    let pdf = read_with(plan_of(&book), look, &book);
    assert_eq!(pdf.with("/Title(Tower)").len(), 1);
    assert_eq!(pdf.with("/Title(Empty heading)").len(), 1);
    assert!(pdf.with("/Title(no heading)").is_empty());
}

#[test]
fn the_outline_can_be_left_out() {
    let one = document(vec![heading("Opening", 1)]);
    let book = book(vec![("One", one.clone()), ("Two", one)]);
    let plan = PdfPlan {
        with_outline: false,
        ..plan_of(&book)
    };
    let pdf = read_with(plan, look(PageSetup::default()), &book);
    assert!(pdf.with("/Title(Opening)").is_empty());
    assert!(pdf.with("/Title(One)").is_empty());
}

#[test]
fn a_pdf_names_the_title_and_authors_of_its_chapters() {
    let one = document(vec![text("text")]);
    let first = with_details(&one, &[("title", "T"), ("author", "Ann")]);
    let second = with_details(&one, &[("title", "U"), ("author", "Bo")]);
    let third = with_details(&one, &[("title", " "), ("author", "Ann")]);
    let single = book(vec![("One", first.clone())]);
    let pdf = read(&single, PageSetup::default());
    assert_eq!(pdf.with("/Title(T)").len(), 1);
    assert_eq!(pdf.with("/Author(Ann)").len(), 1);
    let untitled = book(vec![("One", third.clone())]);
    let pdf = read(&untitled, PageSetup::default());
    assert_eq!(pdf.with("/Title(One)").len(), 1);
    let several = book(vec![("a", first), ("b", second), ("c", third)]);
    let pdf = read(&several, PageSetup::default());
    assert_eq!(pdf.with("/Title(docs)").len(), 1);
    assert_eq!(pdf.with("/Author(Ann, Bo)").len(), 1);
}

#[test]
fn links_lead_to_their_addresses() {
    let marks = Marks {
        link: Some("https://example.org".into()),
        ..Marks::default()
    };
    let linked = Text::from_runs("here", vec![MarkRun { length: 4, marks }]).unwrap();
    let mut nodes = long_text(1_200);
    nodes.push(Node::paragraph(linked));
    let pdf = read(&book(vec![("One", document(nodes))]), PageSetup::default());
    let pages = pdf.pages();
    let with_links: Vec<bool> = pages
        .iter()
        .map(|page| pdf.object(*page).contains("/Annots"))
        .collect();
    assert_eq!(with_links.iter().filter(|has_link| **has_link).count(), 1);
    assert_eq!(with_links.last(), Some(&true));
}

#[test]
fn an_export_writes_the_file_and_counts_pages() {
    let folder = Folder::new();
    let file = folder.path().join("one.pdf");
    let book = book(vec![("One", document(long_text(1_200)))]);
    let export = PdfExport::new(plan_of(&book), look(PageSetup::default()), reading(&book));
    let mut pages = 0;
    let written = export_pdf(&file, export, &Cancel::default(), |step| {
        if let Progress::Pages(count) = step {
            assert_eq!(count, pages + 1);
            pages = count;
        }
    })
    .unwrap();
    assert!(pages > 2);
    assert_eq!(written.exported.pages, pages);
    assert!(written.missing_pictures.is_empty());
    assert!(fs::read(&file).unwrap().starts_with(b"%PDF-"));
}

#[test]
fn an_export_can_run_on_another_thread() {
    let folder = Folder::new();
    let file = folder.path().join("one.pdf");
    let book = book(vec![("One", document(vec![text("text")]))]);
    let export = PdfExport::new(plan_of(&book), look(PageSetup::default()), reading(&book));
    let run = move || export_pdf(&file, export, &Cancel::default(), |_| {}).is_ok();
    assert!(std::thread::spawn(run).join().unwrap());
}

#[test]
fn failed_exports_are_explained_and_leave_no_file() {
    let folder = Folder::new();
    let one = book(vec![("One", document(vec![text("text")]))]);
    let export_to = |file: &str, plan: PdfPlan, cancel: &Cancel| {
        let export = PdfExport::new(plan, look(PageSetup::default()), reading(&one));
        export_pdf(&folder.path().join(file), export, cancel, |_| {}).unwrap_err()
    };
    let unwritable = export_to("missing/one.pdf", plan_of(&one), &Cancel::default());
    assert!(unwritable.to_string().contains("one.pdf"));
    let mut lost = plan_of(&one);
    lost.chapters.push(path("part/lost.odist"));
    let lost = export_to("two.pdf", lost, &Cancel::default());
    assert_eq!(lost.to_string(), "“lost” cannot be read: gone");
    let cancel = Cancel::default();
    cancel.cancel();
    let cancelled = export_to("three.pdf", plan_of(&one), &cancel);
    assert!(matches!(
        cancelled,
        PdfExportError::Export(ExportError::Cancelled)
    ));
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
}

#[test]
fn a_long_chapter_can_be_cancelled_before_its_first_page() {
    let mut pdf = odist_pdf::Document::new(&Details::default());
    let book = book(vec![("One", document(long_text(20_000)))]);
    let mut export = PdfExport::new(plan_of(&book), look(PageSetup::default()), reading(&book));
    let mut steps = 0;
    while pdf.page_count() == 0 {
        assert_eq!(export.fill(&mut pdf).unwrap(), Filled::Partly);
        steps += 1;
    }
    assert!(steps > 5, "{steps}");
}

#[test]
fn links_jump_to_chapters_and_paragraphs_before_and_after_them() {
    let target = heading("Target", 2);
    let mut later = long_text(1_200);
    later.insert(later.len() / 2, target.clone());
    let later = document(later);
    let to = |document: &Document, paragraph| {
        let place = ProjectPlace {
            document: document.id(),
            paragraph,
        };
        linked(&place.to_string())
    };
    let first = document(vec![
        text("start"),
        to(&later, Some(target.id)),
        to(&later, None),
    ]);
    let last = document(vec![to(&first, None), to(&later, Some(target.id))]);
    let book = book(vec![("a", first), ("b", later), ("c", last)]);
    let pdf = read(&book, PageSetup::default());
    let heading = page_of(&pdf, "Target");
    let end = pdf.pages().len() - 1;
    assert!(heading > 1 && heading < end);
    let places = link_places(&pdf);
    let pages: Vec<(usize, usize)> = places.iter().map(|(from, to, _)| (*from, *to)).collect();
    assert_eq!(pages, [(0, heading), (0, 1), (end, 0), (end, heading)]);
    assert_eq!(places[1].2, 0.0);
    assert!(places[0].2 > 50.0, "{places:?}");
    assert_eq!(places[0].2, places[3].2);
}

#[test]
fn a_link_in_a_copied_chapter_stays_in_that_chapter() {
    let target = heading("Target", 1);
    let id = Id::generate();
    let place = ProjectPlace {
        document: id,
        paragraph: Some(target.id),
    };
    let nodes = vec![linked(&place.to_string()), target];
    let one = Document::from_parts(DocumentParts::in_order(id, nodes)).unwrap();
    let pdf = read(
        &book(vec![("a", one.clone()), ("b", one)]),
        PageSetup::default(),
    );
    let places = link_places(&pdf);
    assert_eq!(
        [(places[0].0, places[0].1), (places[1].0, places[1].1)],
        [(0, 0), (1, 1)]
    );
}

#[test]
fn links_that_lead_nowhere_are_only_text() {
    let one = document(vec![text("x")]);
    let known = one.id();
    let unknown = Id::generate();
    let nodes = [
        format!("odist:{unknown}"),
        format!("odist:{known}#{unknown}"),
        format!("odist:{known}#"),
        "odist:notes".to_owned(),
        "file:///etc/passwd".to_owned(),
        "javascript:alert(1)".to_owned(),
        "chapter.md".to_owned(),
        "mailto:".to_owned(),
    ];
    let linking = document(nodes.iter().map(|address| linked(address)).collect());
    let pdf = read(
        &book(vec![("a", one), ("b", linking)]),
        PageSetup::default(),
    );
    assert!(pdf.with("/Subtype/Link").is_empty());
    assert!(pdf.text(1).starts_with("herehere"));
    let plain = document(vec![text("here")]);
    let alone = read(&book(vec![("a", plain)]), PageSetup::default());
    let one_dead = document(vec![linked("odist:notes")]);
    let dead = read(&book(vec![("a", one_dead)]), PageSetup::default());
    assert_eq!(dead.operators(0), alone.operators(0));
    let live = document(vec![linked("https://example.org")]);
    let live = read(&book(vec![("a", live)]), PageSetup::default());
    assert_ne!(live.operators(0), alone.operators(0));
}

#[test]
fn images_reach_a_pdf_photos_as_they_are() {
    let (drawing, photo) = (png(200), jpeg(100));
    let nodes = vec![
        picture(&drawing, ""),
        picture(&photo, ""),
        picture(&photo, ""),
    ];
    let book = book(vec![("One", document(nodes))]);
    let (pdf, missing) = read_with_assets(&book, assets([&drawing, &photo]));
    assert_eq!(pdf.with("/Subtype/Image").len(), 2);
    assert_eq!(pdf.with("/DCTDecode").len(), 1);
    assert!(missing.is_empty());
}

#[test]
fn a_pdf_with_a_lost_image_is_still_finished() {
    let (lost, good) = (png(1), png(2));
    let damaged = Asset::image("image/png", b"\x89PNG\r\n\x1a\nrest").unwrap();
    let second = document(vec![picture(&lost, "map of the town"), picture(&good, "")]);
    let third = document(vec![picture(&damaged, "broken")]);
    let book = book(vec![
        ("a", document(vec![text("x")])),
        ("b", second),
        ("c", third),
    ]);
    let (pdf, missing) = read_with_assets(&book, assets([&good, &damaged]));
    assert_eq!(pdf.pages().len(), 3);
    assert_eq!(pdf.with("/Subtype/Image").len(), 1);
    let named = |chapter: &str, description: &str, page| MissingPicture {
        chapter: path(chapter),
        description: description.into(),
        page: Some(page),
    };
    let expected = [
        named("b.odist", "map of the town", 2),
        named("c.odist", "broken", 3),
    ];
    assert_eq!(missing, expected);
}

#[test]
fn only_the_last_page_and_the_open_chapter_hold_pictures() {
    let count = 6;
    let photos: Vec<Asset> = (0..count).map(|number| jpeg(number * 20)).collect();
    let chapters = photos.iter().enumerate();
    let book: Book = chapters
        .map(|(number, photo)| {
            let nodes = vec![picture(photo, "")];
            (path(&format!("{number}.odist")), document(nodes))
        })
        .collect();
    let handed_out: Rc<RefCell<Vec<Weak<[u8]>>>> = Rc::default();
    let given = handed_out.clone();
    let documents = book.clone();
    let mut most = 0;
    let read = move |chapter: &ProjectPath| {
        let document = documents[chapter].clone();
        let number: usize = chapter.title().parse().unwrap();
        let original = &photos[number];
        let bytes: Arc<[u8]> = original.bytes.to_vec().into();
        given.borrow_mut().push(Arc::downgrade(&bytes));
        let asset = Asset {
            media_type: original.media_type.clone(),
            bytes,
        };
        let assets = Assets::from([(original.id(), asset)]);
        Ok(ChapterContents::new(document, assets))
    };
    let mut export = PdfExport::new(plan_of(&book), look(PageSetup::default()), read);
    let mut pdf = odist_pdf::Document::new(&Details::default());
    while export.fill(&mut pdf).unwrap() == Filled::Partly {
        let alive = handed_out.borrow();
        most = most.max(
            alive
                .iter()
                .filter(|bytes| bytes.strong_count() > 0)
                .count(),
        );
    }
    assert_eq!(pdf.page_count(), usize::from(count));
    assert!(most <= 2, "{most}");
}

#[test]
fn a_table_of_contents_has_the_pages_of_its_headings_and_links_to_them() {
    let far = heading("Far", 1);
    let mut later = long_text(1_200);
    later.push(far);
    let front = document(vec![Node::contents_of_project(), heading("Near", 1)]);
    let own = document(vec![Node::contents(), heading("Last", 1)]);
    let book = book(vec![("a", front), ("b", document(later)), ("c", own)]);
    let setup = PageSetup {
        first_page_number: 5,
        ..PageSetup::default()
    };
    let pdf = read(&book, setup);
    let (target, end) = (page_of(&pdf, "Far"), pdf.pages().len() - 1);
    assert!(target > 1 && target < end);
    let pages = link_places(&pdf)
        .into_iter()
        .map(|(from, to, _)| (from, to));
    let pages: Vec<_> = pages.collect();
    let expected = [
        (0, 0),
        (0, 0),
        (0, 1),
        (0, target),
        (0, end),
        (0, end),
        (end, end),
    ];
    assert_eq!(pages, expected);
    let front = pdf.text(0);
    let numbers = front.split(". ").filter_map(|part| part.strip_prefix('.'));
    let numbers: Vec<&str> = numbers.map(str::trim).collect();
    let mut expected = [0, 0, 1, target, end, end].map(|page| (page + 5).to_string());
    expected[5] += "Near5";
    assert_eq!(numbers, expected, "{front}");
    assert!(front.contains(". . . . ."), "{front}");
}

#[test]
fn page_numbers_can_be_left_out_of_a_table_of_contents() {
    let contents = Node::contents();
    let attributes = contents.attributes.with(
        odist_core::attribute::CONTENTS_PAGE_NUMBERS,
        Some(false.into()),
    );
    let contents = Node {
        attributes,
        ..contents
    };
    let book = book(vec![("a", document(vec![contents, heading("Near", 1)]))]);
    let pdf = read(&book, PageSetup::default());
    assert!(!pdf.text(0).contains(". ."));
    assert_eq!(link_places(&pdf).len(), 1);
}

#[test]
fn chapters_measured_for_the_screen_have_the_pages_of_the_pdf() {
    let mut first = long_text(1_200);
    first.push(heading("Far", 1));
    let mut second = long_text(700);
    second.push(heading("Farther", 2));
    let front = document(vec![Node::contents_of_project(), heading("Near", 1)]);
    let documents = [
        ("a", document(first)),
        ("b", front),
        ("c", document(second)),
    ];
    let styles = look(PageSetup::default()).styles;
    let listed = documents
        .iter()
        .map(|(name, document)| odist_core::ChapterHeadings::of(document, (*name).into(), &styles));
    let project: Arc<[_]> = listed.collect();
    let mut before = 0;
    let mut pages = Vec::new();
    for (name, document) in &documents {
        let look = look(PageSetup::default());
        let chapter = odist_workspace::UnmeasuredChapter {
            document: document.clone(),
            name: (*name).into(),
            project: Arc::clone(&project),
            setup: look.setup,
            styles: look.styles,
            typesetter: look.typesetter,
        };
        let measured = chapter.measure(&Cancel::default()).unwrap();
        let last = measured.headings.last().unwrap().1;
        pages.push((before + last) as usize);
        before += measured.count;
    }
    let pdf = read(&book(documents.into()), PageSetup::default());
    let expected = ["Far", "Near", "Farther"].map(|title| page_of(&pdf, title));
    assert_eq!(pages, expected);
    assert_eq!(before as usize, pdf.pages().len());
}

#[test]
fn headers_name_the_project_and_the_chapter() {
    let book = book(vec![
        ("Calm", document(long_text(900))),
        ("Storm", document(long_text(900))),
    ]);
    let mut texts = RunningTexts::default();
    texts.put(PageNumberPosition::TopLeft, RunningText::Project);
    texts.put(PageNumberPosition::TopRight, RunningText::Chapter);
    let setup = PageSetup {
        running_texts: texts,
        ..PageSetup::default()
    };
    let plan = PdfPlan {
        project: "Weather".into(),
        ..plan_of(&book)
    };
    let pdf = read_with(plan, look(setup), &book);
    let shown = |page: usize| {
        let text = pdf.text(page);
        ["Weather", "Calm", "Storm"].map(|name| text.contains(name))
    };
    let pages = pdf.pages().len();
    assert!(pages >= 4);
    assert_eq!(shown(0), [false; 3]);
    assert_eq!(shown(1), [true, true, false]);
    assert_eq!(shown(pages / 2), [false; 3]);
    assert_eq!(shown(pages - 1), [true, false, true]);
}
