use crate::folder::Folder;
use image::{DynamicImage, ImageFormat};
use odist_core::{
    Document, DocumentParts, Id, Marks, Node, NodeKind, PageSetup, StyleRef, StyleSheet, Text,
};
use odist_interchange::{
    Asset, Assets, Book, BookChapter, ImportError, MAX_JSON_BYTES, MAX_MARKDOWN_BYTES, PageNumbers,
    Picture, to_json, to_plain_text, write_open_document, write_word,
};
use odist_store::{DocumentStore, StoreError};
use odist_workspace::{
    ChapterContents, FileExport, Format, ImportProblem, ImportedChapter, ProjectPath, ProjectPlace,
    import_chapter, imported_picture, write_files,
};
use std::fs::{self, File};
use std::io::Cursor;
use std::path::{Path, PathBuf};

struct Place {
    folder: Folder,
    project: PathBuf,
}

impl Place {
    fn new() -> Self {
        let folder = Folder::new();
        let project = folder.path().join("project");
        fs::create_dir(&project).unwrap();
        Self { folder, project }
    }

    fn file(&self, name: &str, content: impl AsRef<[u8]>) -> PathBuf {
        let file = self.folder.path().join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, content).unwrap();
        file
    }

    fn import(&self, file: &Path) -> Imported {
        let ImportedChapter {
            chapter,
            store,
            missing_pictures,
        } = import_chapter(
            file,
            &self.project,
            &StyleSheet::default(),
            DocumentStore::create,
        )
        .map_err(|error| error.to_string())
        .unwrap_or_else(|error| panic!("{error}"));
        store.close().unwrap();
        let store = DocumentStore::open(&chapter.inside(&self.project)).unwrap();
        let document = store.document().clone();
        let used = odist_interchange::assets_used_by(&document);
        let assets = used
            .into_iter()
            .map(|id| (id.to_owned(), store.asset(id).unwrap().unwrap()))
            .collect();
        store.close().unwrap();
        Imported {
            name: chapter.to_string(),
            document,
            assets,
            missing: missing_pictures,
        }
    }

    fn problem(&self, file: &Path) -> (ImportProblem, String) {
        let before = self.chapters();
        let failed = import_chapter(
            file,
            &self.project,
            &StyleSheet::default(),
            DocumentStore::create,
        );
        let failed = failed.err().unwrap();
        assert_eq!(self.chapters(), before);
        let text = failed.to_string();
        (failed.problem, text)
    }

    fn chapters(&self) -> Vec<String> {
        let entries = fs::read_dir(&self.project).unwrap();
        let mut names: Vec<String> = entries
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

struct Imported {
    name: String,
    document: Document,
    assets: Assets,
    missing: Vec<String>,
}

impl Imported {
    fn pictures(&self) -> Vec<Picture> {
        let nodes = self.document.blocks();
        nodes
            .flat_map(|node| {
                let runs = node.text().map_or(&[][..], Text::runs).iter();
                let objects = runs.filter_map(|run| run.marks.object.clone());
                let inside = objects.filter_map(|object| Picture::of_object(&object));
                Picture::of_block(node).into_iter().chain(inside)
            })
            .collect()
    }
}

fn image_of(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    let picture = DynamicImage::new_rgb8(width, height);
    picture.write_to(&mut bytes, format).unwrap();
    bytes.into_inner()
}

fn png(width: u32, height: u32) -> Vec<u8> {
    image_of(width, height, ImageFormat::Png)
}

fn document(nodes: Vec<Node>) -> Document {
    Document::from_parts(DocumentParts::in_order(Id::generate(), nodes)).unwrap()
}

#[test]
fn a_json_export_becomes_a_new_saved_chapter() {
    let place = Place::new();
    let original = document(vec![
        Node::paragraph(Text::plain("Chapter")).styled(StyleRef::Heading(1)),
        Node::paragraph(Text::plain("plain")),
    ]);
    let file = place.file("doc.json", to_json(&original, &Assets::new()));
    fs::write(place.project.join("doc.odist"), "the chapter that was here").unwrap();
    let first = place.import(&file);
    assert_eq!(first.name, "doc 2.odist");
    assert_ne!(first.document.id(), original.id());
    assert_eq!(first.document.with_id(original.id()), original);
    let second = place.import(&file);
    assert_eq!(second.name, "doc 3.odist");
    assert_ne!(second.document.id(), first.document.id());
    let kept = fs::read(place.project.join("doc.odist")).unwrap();
    assert_eq!(kept, b"the chapter that was here");
}

#[test]
fn markdown_files_bring_the_pictures_beside_them() {
    let place = Place::new();
    place.file("a map.png", png(42, 24));
    let first = place.file(
        "First part.md",
        "# One\n\n![Map](a%20map.png)\n\n**text**\n",
    );
    let second = place.file(
        "second.MARKDOWN",
        "two ![lost](gone.png) ![web](https://example.org/x.png) ![out](/etc/x.png) ![](gone.png)\n",
    );
    let first = place.import(&first);
    assert_eq!(first.name, "First part.odist");
    assert_eq!(first.missing, [""; 0]);
    let blocks: Vec<_> = first.document.blocks().collect();
    assert_eq!(blocks.len(), 3);
    assert_eq!(blocks[0].style, StyleRef::Heading(1));
    let pictures = first.pictures();
    assert_eq!(pictures.len(), 1);
    assert_eq!(
        (pictures[0].pixel_width, pictures[0].pixel_height),
        (42, 24)
    );
    assert_eq!(pictures[0].description, "Map");
    assert_eq!(&first.assets[&pictures[0].asset].bytes[..], png(42, 24));

    let second = place.import(&second);
    assert_eq!(second.missing, ["gone.png", "/etc/x.png"]);
    let text = to_plain_text(&second.document);
    assert_eq!(text.trim_end(), "two lost web out gone.png");
}

#[test]
fn an_exported_chapter_with_a_picture_comes_back_from_markdown() {
    let place = Place::new();
    let made = imported_picture(&png(42, 24)).unwrap();
    let contents = ChapterContents {
        had_changes: false,
        document: document(vec![made.picture.to_block()]),
        assets: [(made.asset.id(), made.asset.clone())].into(),
    };
    let export = FileExport {
        chapter: ProjectPath::new("my book.odist").unwrap(),
        format: Format::Markdown,
        file: place.folder.path().join("my book.md"),
        image_folder: Some("my book-images".to_owned()),
        with_tags: false,
        for_obsidian: false,
        root: place.folder.path().to_owned(),
        may_replace: false,
    };
    let sheet = StyleSheet::default();
    write_files(&[export], &sheet, |_| Ok(contents.clone())).unwrap();
    let imported = place.import(&place.folder.path().join("my book.md"));
    assert_eq!(imported.assets, contents.assets);
    assert_eq!(imported.missing, [""; 0]);
}

#[test]
fn damaged_files_are_refused_and_leave_nothing_behind() {
    let place = Place::new();
    let (problem, text) = place.problem(&place.file("broken.json", "{}"));
    assert!(matches!(
        problem,
        ImportProblem::Refused(ImportError::NotOdist)
    ));
    assert_eq!(
        text,
        "“broken.json” cannot be imported: the file is not an Odist JSON export"
    );
    let (problem, _) = place.problem(&place.file("bad.md", b"\xff\xfe"));
    assert!(matches!(
        problem,
        ImportProblem::Refused(ImportError::NotText)
    ));
    let (problem, _) = place.problem(&place.folder.path().join("missing.md"));
    assert!(matches!(problem, ImportProblem::Unreadable(_)));
    let folder = place.folder.path().join("folder.md");
    fs::create_dir(&folder).unwrap();
    assert!(matches!(place.problem(&folder).0, ImportProblem::NotAFile));
}

#[test]
fn huge_files_are_refused() {
    let place = Place::new();
    for (name, most) in [("a.md", MAX_MARKDOWN_BYTES), ("a.json", MAX_JSON_BYTES)] {
        let file = place.file(name, "");
        let size = u64::try_from(most).unwrap() + 1;
        File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_len(size)
            .unwrap();
        assert!(matches!(
            place.problem(&file).0,
            ImportProblem::Refused(ImportError::TooLarge)
        ));
        fs::remove_file(file).unwrap();
    }
}

#[test]
fn a_chapter_that_cannot_be_saved_gives_the_reason() {
    let place = Place::new();
    let file = place.file("a.md", "text");
    let mut tried = Vec::new();
    let failed = import_chapter(
        &file,
        &place.project,
        &StyleSheet::default(),
        |path, _, _| {
            tried.push(path.to_owned());
            Err(StoreError::DiskFull)
        },
    );
    assert!(matches!(
        failed.err().unwrap().problem,
        ImportProblem::NotSaved(StoreError::DiskFull)
    ));
    assert_eq!(tried, [place.project.join("a.odist")]);
}

#[test]
fn a_name_taken_in_the_meantime_is_left_alone() {
    let place = Place::new();
    let file = place.file("a.md", "text");
    let imported = import_chapter(
        &file,
        &place.project,
        &StyleSheet::default(),
        |path, document, assets| {
            if path.ends_with("a.odist") {
                fs::write(path, "someone else's").unwrap();
            }
            DocumentStore::create(path, document, assets)
        },
    );
    let imported = imported.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(imported.chapter.as_str(), "a 2.odist");
    imported.store.close().unwrap();
    let other = fs::read(place.project.join("a.odist")).unwrap();
    assert_eq!(other, b"someone else's");
}

#[test]
fn names_become_usable_for_a_chapter() {
    let place = Place::new();
    let long = "é".repeat(100);
    for (file, chapter) in [
        ("a.b.md".to_owned(), "a.b.odist".to_owned()),
        (".hidden.md".to_owned(), "hidden.odist".to_owned()),
        ("....md".to_owned(), "Imported.odist".to_owned()),
        (format!("{long}.md"), format!("{}.odist", "é".repeat(90))),
    ] {
        let imported = place.import(&place.file(&file, "text"));
        assert_eq!(imported.name, chapter);
    }
}

#[cfg(unix)]
fn link_folder(from: &Path, to: &Path) {
    std::os::unix::fs::symlink(to, from).unwrap();
}

#[cfg(windows)]
fn link_folder(from: &Path, to: &Path) {
    let mut command = std::process::Command::new("cmd");
    let made = command.args(["/c", "mklink", "/J"]).arg(from).arg(to);
    assert!(made.output().unwrap().status.success());
}

#[test]
fn pictures_outside_the_folder_are_never_read() {
    let place = Place::new();
    place.file("private/secret.png", png(5, 5));
    place.file("book/inside/map.png", png(6, 6));
    let book = place.folder.path().join("book");
    link_folder(&book.join("out"), &place.folder.path().join("private"));
    link_folder(&book.join("same"), &book.join("inside"));
    link_folder(&book.join("%6fut"), &place.folder.path().join("private"));
    let file = place.file(
        "book/a.md",
        "![](../private/secret.png) ![](%6fut/secret.png) ![](same/map.png)",
    );
    let imported = place.import(&file);
    assert_eq!(
        imported.missing,
        ["../private/secret.png", "%6fut/secret.png"]
    );
    let widths: Vec<u32> = imported
        .pictures()
        .iter()
        .map(|picture| picture.pixel_width)
        .collect();
    assert_eq!(widths, [6]);
}

#[test]
fn damaged_pictures_are_listed_and_repeated_ones_kept_once() {
    let place = Place::new();
    place.file("broken.png", b"\x89PNG\r\n\x1a\nrest");
    place.file("map.png", png(6, 6));
    let file = place.file("a.md", "![](broken.png) ![a](map.png) ![b](./map.png)");
    let imported = place.import(&file);
    assert_eq!(imported.missing, ["broken.png"]);
    assert_eq!(imported.pictures().len(), 2);
    assert_eq!(imported.assets.len(), 1);
}

#[test]
fn json_brings_only_the_pictures_it_shows_and_names_missing_ones() {
    let place = Place::new();
    let used = imported_picture(&png(4, 4)).unwrap();
    let unused = Asset::image("image/png", &png(3, 3)).unwrap();
    let lost = Picture {
        asset: "0".repeat(64),
        description: "Old map".into(),
        ..used.picture.clone()
    };
    let original = document(vec![used.picture.to_block(), lost.to_block()]);
    let assets: Assets = [
        (used.asset.id(), used.asset.clone()),
        (unused.id(), unused.clone()),
    ]
    .into();
    let file = place.file("a.json", to_json(&original, &assets));
    let ImportedChapter {
        store,
        missing_pictures,
        ..
    } = import_chapter(
        &file,
        &place.project,
        &StyleSheet::default(),
        DocumentStore::create,
    )
    .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(missing_pictures, ["Old map"]);
    assert_eq!(store.asset(&used.asset.id()).unwrap(), Some(used.asset));
    assert_eq!(store.asset(&unused.id()).unwrap(), None);
    store.close().unwrap();
}

fn linked(address: &str) -> Node {
    let link = Some(address.into());
    let marks = Marks {
        link,
        ..Marks::default()
    };
    Node::paragraph(Text::marked("to", marks))
}

fn links(document: &Document) -> Vec<String> {
    let texts = document.blocks().filter_map(|node| node.text());
    let runs = texts.flat_map(|text| text.runs().to_vec());
    let links = runs.filter_map(|run| Some(run.marks.link?.to_string()));
    links.collect()
}

#[test]
fn links_to_the_chapter_itself_follow_its_new_id() {
    let place = Place::new();
    let (own, other) = (Id::generate(), Id::generate());
    let heading = Node::paragraph(Text::plain("Title"));
    let to_heading = format!("odist:{own}#{}", heading.id);
    let elsewhere = format!("odist:{other}#{}", heading.id);
    let cell = Node::container(NodeKind::Cell);
    let row = Node::container(NodeKind::Row);
    let table = Node::container(NodeKind::Table);
    let notes = Node::container(NodeKind::Notes);
    let note = Node::container(NodeKind::Footnote);
    let original = Document::from_parts(DocumentParts::in_order(
        own,
        vec![
            heading.clone(),
            linked(&to_heading),
            table.clone(),
            row.clone().inside(Some(table.id)),
            cell.clone().inside(Some(row.id)),
            linked(&format!("odist:{own}")).inside(Some(cell.id)),
            linked(&elsewhere),
            linked("https://example.org"),
            notes.clone(),
            note.clone().inside(Some(notes.id)),
            linked(&to_heading).inside(Some(note.id)),
        ],
    ))
    .unwrap();
    let file = place.file("a.json", to_json(&original, &Assets::new()));
    let imported = place.import(&file).document;
    let new = imported.id();
    assert_ne!(new, own);
    let moved = format!("odist:{new}#{}", heading.id);
    let expected = [
        moved.clone(),
        format!("odist:{new}"),
        elsewhere,
        "https://example.org".to_owned(),
        moved,
    ];
    assert_eq!(links(&imported), expected);
}

#[test]
fn a_picture_is_found_by_its_name_as_written_and_then_decoded() {
    let place = Place::new();
    place.file("a%20b.png", png(5, 5));
    place.file("a b.png", png(6, 6));
    place.file("c d.png", png(7, 7));
    place.file("e%20f.png", b"damaged");
    place.file("e f.png", png(8, 8));
    let file = place.file("a.md", "![](a%20b.png) ![](c%20d.png) ![](e%20f.png)");
    let imported = place.import(&file);
    let widths: Vec<u32> = imported
        .pictures()
        .iter()
        .map(|picture| picture.pixel_width)
        .collect();
    assert_eq!(widths, [5, 7, 8]);
    assert_eq!(imported.missing, [""; 0]);
}

fn office_file(document: Document, asset: &Asset, is_open_document: bool) -> Vec<u8> {
    let sheet = StyleSheet::default();
    let chapters = [BookChapter {
        name: "One".into(),
        document,
    }];
    let book = Book {
        title: "Book",
        project: "Book",
        chapters: &chapters,
        sheet: &sheet,
        setup: PageSetup::default(),
        language: None,
        created_ms: None,
        pages: &PageNumbers::new(),
        place_of_link: |address| {
            let place = ProjectPlace::of_link(address)?;
            Some((place.document, place.paragraph))
        },
    };
    let mut find = |_: usize, _: &str| Some(asset.clone());
    let written = if is_open_document {
        write_open_document(&book, &mut find, &|| false)
    } else {
        write_word(&book, &mut find, &|| false)
    };
    written.unwrap()
}

#[test]
fn an_office_file_keeps_its_pictures_and_the_links_inside_it() {
    for (name, is_open_document) in [("A book.docx", false), ("A book.odt", true)] {
        check_office_file(name, is_open_document);
    }
}

fn check_office_file(name: &str, is_open_document: bool) {
    let place = Place::new();
    let picture = imported_picture(&png(4, 2)).unwrap();
    let node = |text: &str| Node::paragraph(Text::plain(text));
    let target = node("Later").styled(StyleRef::Heading(1));
    let id = Id::generate();
    let link = Marks {
        link: Some(format!("odist:{id}#{}", target.id).into()),
        ..Marks::default()
    };
    let shown = Picture {
        description: "A map".into(),
        ..picture.picture.clone()
    };
    let nodes = vec![
        Node::paragraph(Text::marked("see below", link)),
        shown.to_block(),
        target,
    ];
    let document = Document::from_parts(DocumentParts::in_order(id, nodes)).unwrap();
    let file = place.file(
        name,
        office_file(document, &picture.asset, is_open_document),
    );
    let imported = place.import(&file);
    assert_eq!(imported.name, "A book.odist");
    assert!(imported.missing.is_empty());
    assert_eq!(imported.pictures(), [shown]);
    assert_eq!(imported.assets.len(), 1);
    let document = &imported.document;
    let runs = document.block_at(0).unwrap().text().unwrap().runs();
    let link = runs[0].marks.link.as_deref().unwrap();
    let to = ProjectPlace::of_link(link).unwrap();
    assert_eq!(to.document, document.id());
    assert_eq!(to.paragraph, Some(document.block_at(2).unwrap().id));
}

#[test]
fn an_old_or_damaged_word_file_is_refused() {
    let place = Place::new();
    for name in ["old.doc", "broken.docx", "broken.odt"] {
        let file = place.file(name, b"\xD0\xCF\x11\xE0 not a zip");
        let (problem, _) = place.problem(&file);
        let ImportProblem::Refused(problem) = problem else {
            panic!("{name}");
        };
        assert_eq!(problem, ImportError::NotAnOfficeFile);
    }
}
