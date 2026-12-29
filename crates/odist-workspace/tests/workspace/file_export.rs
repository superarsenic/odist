use crate::folder::Folder;
use crate::path;
use odist_core::{Document, DocumentParts, Id, Marks, Node, StyleRef, StyleSheet, Text};
use odist_interchange::{Asset, Assets, MarkdownChoices, Picture};
use odist_workspace::{
    ChapterContents, ExportStopped, FileExport, FileProblem, Format, ProjectPath, ProjectPlace,
    WrittenFiles, listed_alone, text_of, write_files,
};
use std::fs;
use std::path::Path;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nrest";

fn asset() -> Asset {
    Asset::image("image/png", PNG).unwrap()
}

fn contents(with_asset: bool) -> ChapterContents {
    let picture = Picture {
        asset: asset().id(),
        pixel_width: 4,
        pixel_height: 3,
        description: "map".into(),
    };
    let nodes = vec![Node::paragraph(Text::plain("The end.")), picture.to_block()];
    let assets = with_asset.then(|| (asset().id(), asset()));
    ChapterContents {
        had_changes: false,
        document: Document::from_parts(DocumentParts::in_order(Id::generate(), nodes)).unwrap(),
        assets: assets.into_iter().collect::<Assets>(),
    }
}

fn export(folder: &Folder, file: &str, format: Format) -> FileExport {
    FileExport {
        chapter: path(&format!("{file}.odist")),
        format,
        file: folder.path().join(file),
        image_folder: (format == Format::Markdown).then(|| "one-images".to_owned()),
        with_tags: false,
        for_obsidian: false,
        root: folder.path().to_owned(),
        may_replace: false,
    }
}

fn write(exports: &[FileExport]) -> Result<WrittenFiles, ExportStopped> {
    write_files(exports, &StyleSheet::default(), |chapter: &ProjectPath| {
        if chapter.title().starts_with("lost") {
            return Err("gone".to_owned());
        }
        Ok(contents(!chapter.title().starts_with("bare")))
    })
}

fn names_in(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).unwrap();
    let mut names: Vec<String> = entries
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn markdown_gets_its_pictures_in_a_folder() {
    let folder = Folder::new();
    let one = export(&folder, "part/one.md", Format::Markdown);
    let written = write(std::slice::from_ref(&one)).unwrap();
    let name = asset().file_name(&asset().id());
    let picture = folder.path().join("part").join("one-images").join(&name);
    assert_eq!(fs::read(&picture).unwrap(), PNG);
    let text = fs::read_to_string(&one.file).unwrap();
    assert!(text.contains(&format!("one-images/{name}")), "{text}");
    assert_eq!(written.files, [picture, one.file]);
    assert!(written.missing_pictures.is_empty());
}

#[test]
fn text_and_json_are_single_files() {
    let folder = Folder::new();
    let exports = [
        export(&folder, "one.txt", Format::Text),
        export(&folder, "one.json", Format::Json),
    ];
    write(&exports).unwrap();
    assert_eq!(names_in(folder.path()), ["one.json", "one.txt"]);
    let text = fs::read_to_string(&exports[0].file).unwrap();
    assert!(text.starts_with("The end.\n"), "{text}");
}

#[test]
fn a_missing_picture_is_named_and_makes_no_folder() {
    let folder = Folder::new();
    let exports = [
        export(&folder, "bare.md", Format::Markdown),
        export(&folder, "bare.txt", Format::Text),
    ];
    let written = write(&exports).unwrap();
    assert_eq!(names_in(folder.path()), ["bare.md", "bare.txt"]);
    assert_eq!(written.missing_pictures.len(), 1);
    let missing = &written.missing_pictures[0];
    assert_eq!(missing.chapter, path("bare.md.odist"));
    assert_eq!(missing.description, "map");
}

#[test]
fn a_file_nobody_agreed_to_replace_stays() {
    let folder = Folder::new();
    fs::write(folder.path().join("two.txt"), "mine").unwrap();
    let mut exports = [
        export(&folder, "one.txt", Format::Text),
        export(&folder, "two.txt", Format::Text),
        export(&folder, "three.txt", Format::Text),
    ];
    let stopped = write(&exports).unwrap_err();
    assert!(matches!(&stopped.problem, FileProblem::Exists(file) if *file == exports[1].file));
    assert_eq!(stopped.written, [exports[0].file.clone()]);
    let told = stopped.to_string();
    assert!(told.contains("two.txt exists already"), "{told}");
    assert!(told.contains("were written before") && told.contains("one.txt"));
    assert_eq!(names_in(folder.path()), ["one.txt", "two.txt"]);
    assert_eq!(fs::read(&exports[1].file).unwrap(), b"mine");
    for export in &mut exports {
        export.may_replace = true;
    }
    assert_eq!(write(&exports).unwrap().files.len(), 3);
    assert_ne!(fs::read(&exports[1].file).unwrap(), b"mine");
}

#[test]
fn a_picture_file_with_other_contents_stays() {
    let folder = Folder::new();
    let one = export(&folder, "one.md", Format::Markdown);
    let name = asset().file_name(&asset().id());
    let picture = folder.path().join("one-images").join(name);
    fs::create_dir(folder.path().join("one-images")).unwrap();
    fs::write(&picture, "mine").unwrap();
    let stopped = write(std::slice::from_ref(&one)).unwrap_err();
    assert!(matches!(&stopped.problem, FileProblem::Exists(file) if *file == picture));
    assert_eq!(
        stopped.to_string().split(". ").last(),
        Some("No file was written")
    );
    fs::write(&picture, PNG).unwrap();
    assert_eq!(write(std::slice::from_ref(&one)).unwrap().files, [one.file]);
}

#[test]
fn an_unreadable_chapter_stops_the_export_without_its_file() {
    let folder = Folder::new();
    let exports = [
        export(&folder, "one.txt", Format::Text),
        export(&folder, "lost.txt", Format::Text),
    ];
    let stopped = write(&exports).unwrap_err();
    assert!(stopped.to_string().contains("cannot be read: gone"));
    assert_eq!(stopped.written.len(), 1);
    assert_eq!(names_in(folder.path()), ["one.txt"]);
}

#[test]
fn a_file_that_cannot_be_written_leaves_nothing_behind() {
    let folder = Folder::new();
    folder.write("part");
    let stopped = write(&[export(&folder, "part/one.txt", Format::Text)]).unwrap_err();
    assert!(matches!(
        stopped.problem,
        FileProblem::File { .. } | FileProblem::Exists(_)
    ));
    assert_eq!(names_in(folder.path()), ["part"]);
}

#[test]
fn a_list_of_the_project_links_to_the_files_of_the_exported_chapters() {
    let folder = Folder::new();
    let heading = |text| Node::paragraph(Text::plain(text)).styled(StyleRef::Heading(1));
    let documents = [
        ("list.md", vec![Node::contents_of_project()]),
        ("one.md", vec![heading("First")]),
        ("bare.md", vec![Node::paragraph(Text::plain("words"))]),
    ]
    .map(|(name, nodes)| {
        let parts = DocumentParts::in_order(Id::generate(), nodes);
        (
            path(&format!("{name}.odist")),
            Document::from_parts(parts).unwrap(),
        )
    });
    let exports = ["list.md", "one.md", "bare.md"].map(|name| FileExport {
        image_folder: None,
        ..export(&folder, name, Format::Markdown)
    });
    let read = |chapter: &ProjectPath| {
        let found = documents.iter().find(|(name, _)| name == chapter);
        Ok(ChapterContents::new(
            found.unwrap().1.clone(),
            Assets::new(),
        ))
    };
    write_files(&exports, &StyleSheet::default(), read).unwrap();
    let written = fs::read_to_string(folder.path().join("list.md")).unwrap();
    let title = |name: &str| path(&format!("{name}.odist")).title().to_owned();
    let expected = format!(
        "- [{}](<one.md#first>)\n  - [First](<one.md#first>)\n- [{}](<bare.md>)\n",
        title("one.md"),
        title("bare.md")
    );
    assert_eq!(written, expected);
}

fn link_to(text: &str, document: Id, paragraph: Option<Id>) -> Node {
    let place = ProjectPlace {
        document,
        paragraph,
    };
    let marks = Marks {
        link: Some(place.to_string().into()),
        ..Marks::default()
    };
    Node::paragraph(Text::marked(text, marks))
}

fn chapter(id: Id, nodes: Vec<Node>) -> Document {
    Document::from_parts(DocumentParts::in_order(id, nodes)).unwrap()
}

fn written_with(folder: &Folder, chapters: &[(&str, Document)], for_obsidian: bool) -> Vec<String> {
    let exports: Vec<_> = chapters
        .iter()
        .map(|(name, _)| FileExport {
            image_folder: None,
            for_obsidian,
            may_replace: true,
            ..export(folder, name, Format::Markdown)
        })
        .collect();
    let read = |wanted: &ProjectPath| {
        let found = chapters
            .iter()
            .find(|(name, _)| path(&format!("{name}.odist")) == *wanted);
        let document = found.unwrap().1.clone();
        Ok(ChapterContents::new(document, Assets::new()))
    };
    write_files(&exports, &StyleSheet::default(), read).unwrap();
    let texts = exports
        .iter()
        .map(|export| fs::read_to_string(&export.file).unwrap());
    texts.collect()
}

#[test]
fn links_between_exported_chapters_lead_to_their_files() {
    let folder = Folder::new();
    let quay = Node::paragraph(Text::plain("The: Quay")).styled(StyleRef::Heading(2));
    let words = Node::paragraph(Text::plain("words"));
    let (to_quay, to_words) = (Some(quay.id), Some(words.id));
    let port = chapter(Id::generate(), vec![quay, words]);
    let own = Id::generate();
    let below = Node::paragraph(Text::plain("Below")).styled(StyleRef::Heading(1));
    let start = chapter(
        own,
        vec![
            link_to("chapter", port.id(), None),
            link_to("heading", port.id(), to_quay),
            link_to("paragraph", port.id(), to_words),
            link_to("gone", Id::generate(), None),
            link_to("here", own, Some(below.id)),
            below,
        ],
    );
    let back = chapter(Id::generate(), vec![link_to("back", port.id(), None)]);
    let chapters = [
        ("start.md", start),
        ("part/The Port.md", port),
        ("part/back.md", back),
    ];
    let written = written_with(&folder, &chapters, false);
    assert_eq!(
        written[0],
        "[chapter](<part/The Port.md>)\n\n[heading](<part/The Port.md#the-quay>)\n\n\
         [paragraph](<part/The Port.md>)\n\ngone\n\n[here](<#below>)\n\n# Below\n"
    );
    assert_eq!(written[2], "[back](<The Port.md>)\n");
    let written = written_with(&folder, &chapters, true);
    assert_eq!(
        written[0],
        "[[The Port|chapter]]\n\n[[The Port#The Quay|heading]]\n\n\
         [[The Port|paragraph]]\n\ngone\n\n[[#Below|here]]\n\n# Below\n"
    );
}

#[test]
fn chapters_with_the_same_name_are_linked_by_their_path() {
    let folder = Folder::new();
    let empty = || chapter(Id::generate(), vec![Node::paragraph(Text::plain("x"))]);
    let (one, two, three) = (empty(), empty(), empty());
    let start = chapter(
        Id::generate(),
        vec![
            link_to("one", one.id(), None),
            link_to("two", two.id(), None),
            link_to("v1.2", three.id(), None),
        ],
    );
    let chapters = [
        ("a/start.md", start),
        ("a/b/Port 1.5.md", one),
        ("a/port 1.5.md", two),
        ("a/v1.2.md", three),
    ];
    let written = written_with(&folder, &chapters, true);
    assert_eq!(
        written[0],
        "[[a/b/Port 1.5|one]]\n\n[[a/port 1.5|two]]\n\n[[v1.2]]\n"
    );
}

#[test]
fn a_link_in_a_copied_chapter_stays_in_its_own_file() {
    let folder = Folder::new();
    let heading = Node::paragraph(Text::plain("Here")).styled(StyleRef::Heading(1));
    let id = Id::generate();
    let one = chapter(id, vec![link_to("x", id, Some(heading.id)), heading]);
    let written = written_with(&folder, &[("a.md", one.clone()), ("b.md", one)], false);
    assert_eq!(written[0], "[x](<#here>)\n\n# Here\n");
    assert_eq!(written[1], written[0]);
}

#[test]
fn a_chapter_alone_links_to_its_own_headings() {
    let heading = Node::paragraph(Text::plain("Here")).styled(StyleRef::Heading(1));
    let id = Id::generate();
    let nodes = vec![
        link_to("x", id, Some(heading.id)),
        link_to("all", id, None),
        link_to("other", Id::generate(), None),
        heading,
    ];
    let document = chapter(id, nodes);
    let sheet = StyleSheet::default();
    let listed = listed_alone(&document, &sheet, Path::new("One.md"));
    let text = text_of(
        Format::Markdown,
        &document,
        &sheet,
        &Assets::new(),
        None,
        &listed,
        MarkdownChoices::default(),
    );
    let expected = "[x](<#here>)\n\n[all](<One.md>)\n\nother\n\n# Here\n";
    assert_eq!(text.unwrap(), expected);
}
