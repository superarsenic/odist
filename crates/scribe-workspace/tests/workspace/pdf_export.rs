use crate::folder::Folder;
use crate::path;
use crate::reader::{self, Reader};
use scribe_core::style::Styles;
use scribe_core::{
    Document, DocumentParts, Id, MarkRun, Marks, Node, Operation, PageSetup, StyleRef, StyleSheet,
    Text, Transaction,
};
use scribe_pdf::{Cancel, Compression, Details, ExportError, Filled, Progress};
use scribe_text::{Typesetter, synthetic_novel};
use scribe_workspace::{
    ExportPlan, ExportScope, PdfExport, PdfExportError, PdfLook, PdfPlan, ProjectPath, export_pdf,
};
use serde_json::json;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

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
        .map(|(name, document)| (path(&format!("{name}.scribe")), document))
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

fn reading(book: &Book) -> impl FnMut(&ProjectPath) -> Result<Document, String> + use<> {
    let book = book.clone();
    move |chapter| book.get(chapter).cloned().ok_or_else(|| "gone".to_owned())
}

fn read_with(plan: PdfPlan, look: PdfLook, book: &Book) -> Reader {
    let mut pdf =
        scribe_pdf::Document::with_compression(&Details::default(), Compression::Readable);
    let mut export = PdfExport::new(plan, look, reading(book));
    while export.fill(&mut pdf).unwrap() == Filled::Partly {}
    Reader::new(&pdf.finish().unwrap().bytes)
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

#[test]
fn chapters_follow_the_plan_and_not_the_alphabet() {
    let book = book(vec![
        ("a", document(vec![text("alpha")])),
        ("b", document(vec![text("beta")])),
    ]);
    let plan = PdfPlan {
        chapters: vec![path("b.scribe"), path("a.scribe")],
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
    let exported = export_pdf(&file, export, &Cancel::default(), |step| {
        if let Progress::Pages(count) = step {
            assert_eq!(count, pages + 1);
            pages = count;
        }
    })
    .unwrap();
    assert!(pages > 2);
    assert_eq!(exported.pages, pages);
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
    lost.chapters.push(path("part/lost.scribe"));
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
    let mut pdf = scribe_pdf::Document::new(&Details::default());
    let book = book(vec![("One", document(long_text(20_000)))]);
    let mut export = PdfExport::new(plan_of(&book), look(PageSetup::default()), reading(&book));
    let mut steps = 0;
    while pdf.page_count() == 0 {
        assert_eq!(export.fill(&mut pdf).unwrap(), Filled::Partly);
        steps += 1;
    }
    assert!(steps > 5, "{steps}");
}
