use crate::folder::Folder;
use crate::path;
use odist_core::{Document, DocumentParts, Id, Node, StyleRef, StyleSheet, Text};
use odist_interchange::{Asset, Assets, Picture};
use odist_workspace::{
    ChapterContents, ExportStopped, FileExport, FileProblem, Format, ProjectPath, WrittenFiles,
    write_files,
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
