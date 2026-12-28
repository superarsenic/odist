use crate::folder::Folder;
use crate::path;
use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use odist_core::{
    Document, DocumentParts, Id, Node, PageSetup, ParagraphBreak, StyleRef, StyleSheet, Text,
    attribute,
};
use odist_interchange::Assets;
use odist_pdf::Cancel;
use odist_text::Typesetter;
use odist_workspace::{
    ChapterContents, OfficeExportError, OfficeKind, OfficeLook, PdfLook, PdfPlan, ProjectPath,
    export_office, imported_picture,
};
use std::fs::File;
use std::io::{Cursor, Read};
use std::path::Path;

fn text(text: &str) -> Node {
    Node::paragraph(Text::plain(text))
}

fn on_a_new_page(node: Node) -> Node {
    let value = Some(ParagraphBreak::Page.name().into());
    let attributes = node.attributes.with(attribute::BREAK, value);
    Node { attributes, ..node }
}

fn document(nodes: Vec<Node>) -> Document {
    Document::from_parts(DocumentParts::in_order(Id::generate(), nodes)).unwrap()
}

fn look() -> OfficeLook {
    let sheet = StyleSheet::default();
    OfficeLook {
        pages: PdfLook {
            setup: PageSetup::default(),
            styles: sheet.resolved().clone(),
            typesetter: Typesetter::with_bundled_fonts(),
            language: Some("en".into()),
            created: None,
        },
        sheet,
        created_ms: None,
    }
}

fn plan(chapters: &[&str]) -> PdfPlan {
    PdfPlan {
        chapters: chapters.iter().map(|name| path(name)).collect(),
        title: "Book".into(),
        project: "Book".into(),
        with_outline: false,
    }
}

fn entry(file: &Path, name: &str) -> Vec<u8> {
    let mut archive = zip::ZipArchive::new(File::open(file).unwrap()).unwrap();
    let mut bytes = Vec::new();
    let mut entry = archive.by_name(name).unwrap();
    entry.read_to_end(&mut bytes).unwrap();
    bytes
}

#[test]
fn a_book_becomes_one_file_with_its_page_numbers_and_pictures() {
    let folder = Folder::new();
    let mut bytes = Cursor::new(Vec::new());
    let image: DynamicImage = RgbImage::from_pixel(6, 4, Rgb([10, 20, 30])).into();
    image.write_to(&mut bytes, ImageFormat::WebP).unwrap();
    let picture = imported_picture(&bytes.into_inner()).unwrap();
    let mut lost = picture.picture.clone();
    lost.asset = "b".repeat(64);
    lost.description = "a lost map".into();
    let one = document(vec![
        Node::contents_of_project(),
        on_a_new_page(text("Start").styled(StyleRef::Heading(1))),
        picture.picture.to_block(),
        lost.to_block(),
        text("end"),
    ]);
    let two = document(vec![text("Finish").styled(StyleRef::Heading(1)), text("x")]);
    let read = |chapter: &ProjectPath| {
        let document = if *chapter == path("one.odist") {
            one.clone()
        } else {
            two.clone()
        };
        let assets = Assets::from([(picture.picture.asset.clone(), picture.asset.clone())]);
        Ok(ChapterContents::new(document, assets))
    };
    let file = folder.path().join("book.docx");
    let plan = plan(&["one.odist", "two.odist"]);
    let missing = export_office(
        (&file, OfficeKind::Word),
        plan.clone(),
        look(),
        read,
        &Cancel::default(),
    )
    .unwrap();
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].description, "a lost map");
    assert_eq!(missing[0].chapter, path("one.odist"));
    let written = String::from_utf8(entry(&file, "word/document.xml")).unwrap();
    let pages: Vec<&str> = written
        .split(" PAGEREF ")
        .skip(1)
        .map(|part| {
            let (_, after) = part.split_once("<w:t xml:space=\"preserve\">").unwrap();
            after.split_once('<').unwrap().0
        })
        .collect();
    assert_eq!(pages, ["1", "2", "3", "3"]);
    assert!(written.contains("a lost map"));
    let image = entry(&file, "word/media/image1.png");
    assert_eq!(image::guess_format(&image).unwrap(), ImageFormat::Png);

    let file = folder.path().join("book.odt");
    let to = (file.as_path(), OfficeKind::OpenDocument);
    let missing = export_office(to, plan, look(), read, &Cancel::default()).unwrap();
    assert_eq!(missing.len(), 1);
    let written = String::from_utf8(entry(&file, "content.xml")).unwrap();
    let numbers = written.split("<text:bookmark-ref ").skip(1);
    let pages: Vec<&str> = numbers
        .map(|part| {
            let (_, after) = part.split_once('>').unwrap();
            after.split_once('<').unwrap().0
        })
        .collect();
    assert_eq!(pages, ["1", "2", "3", "3"]);
    assert!(written.contains("a lost map"));
    let image = entry(&file, "Pictures/image1.png");
    assert_eq!(image::guess_format(&image).unwrap(), ImageFormat::Png);
}

#[test]
fn a_stopped_export_leaves_no_file() {
    let folder = Folder::new();
    let file = folder.path().join("book.docx");
    let cancel = Cancel::default();
    let gone = |_: &ProjectPath| Err("gone".to_owned());
    let stopped = export_office(
        (&file, OfficeKind::Word),
        plan(&["one.odist"]),
        look(),
        gone,
        &cancel,
    );
    let problem = stopped.unwrap_err().to_string();
    assert_eq!(problem, "“one” cannot be read: gone");
    cancel.cancel();
    let stopped = export_office(
        (&file, OfficeKind::Word),
        plan(&["one.odist"]),
        look(),
        gone,
        &cancel,
    );
    assert!(matches!(stopped, Err(OfficeExportError::Cancelled)));
    assert!(!file.exists());
}
