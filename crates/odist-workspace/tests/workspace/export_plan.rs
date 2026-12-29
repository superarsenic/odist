use crate::folder::Folder;
use crate::path;
use odist_core::{Document, DocumentParts, Id, Node, StyleSheet, Text};
use odist_interchange::{Asset, Assets, Picture, from_markdown};
use odist_workspace::{
    CannotExport, ExportPlan, ExportScope, ExportTarget, FileExport, Format, ProjectPath,
    chapters_in, preview_of, text_of,
};
use std::path::{Path, PathBuf};

fn book() -> Vec<ProjectPath> {
    ["part/end.odist", "doc.odist", "two.odist"]
        .map(path)
        .to_vec()
}

fn plan(scope: ExportScope) -> ExportPlan {
    let mut plan = ExportPlan::default();
    let current = path("doc.odist");
    plan.begin(Path::new("work/docs"), book(), Some(&current), scope);
    plan
}

fn names<'a>(chapters: impl Iterator<Item = &'a ProjectPath>) -> Vec<&'a str> {
    chapters.map(ProjectPath::as_str).collect()
}

fn files(target: Result<ExportTarget, CannotExport>) -> Vec<FileExport> {
    match target {
        Ok(ExportTarget::Files(files)) => files,
        other => panic!("{other:?}"),
    }
}

fn paths(files: &[FileExport]) -> Vec<PathBuf> {
    files.iter().map(|export| export.file.clone()).collect()
}

#[test]
fn chapters_come_in_the_order_of_the_sidebar() {
    let folder = Folder::new();
    for file in [
        "b.odist",
        "A.odist",
        "z part/2.odist",
        "z part/inner/1.odist",
        "notes.txt",
        ".hidden/a.odist",
    ] {
        folder.write(file);
    }
    let chapters = chapters_in(folder.path()).unwrap();
    let expected = [
        "z part/inner/1.odist",
        "z part/2.odist",
        "A.odist",
        "b.odist",
    ];
    assert_eq!(names(chapters.iter()), expected);
    assert!(chapters_in(&folder.path().join("missing")).is_err());
}

#[test]
fn the_open_chapter_or_all_chapters_are_ticked() {
    let chapter = plan(ExportScope::Chapter);
    assert_eq!(names(chapter.included()), ["doc.odist"]);
    assert_eq!(chapter.file_name(), "doc.pdf");
    assert_eq!(chapter.shown(), Some(&path("doc.odist")));
    let project = plan(ExportScope::Project);
    assert_eq!(names(project.included()), names(book().iter()));
    assert_eq!(project.file_name(), "docs.pdf");
    assert!(!project.makes_several_files());
}

#[test]
fn without_an_open_chapter_the_first_one_is_shown() {
    let mut plan = ExportPlan::default();
    plan.begin(Path::new("docs"), book(), None, ExportScope::Chapter);
    assert_eq!(names(plan.included()), ["part/end.odist"]);
    let missing = path("deep/below.odist");
    plan.begin(
        Path::new("docs"),
        book(),
        Some(&missing),
        ExportScope::Chapter,
    );
    assert_eq!(names(plan.included()), ["deep/below.odist"]);
    plan.begin(Path::new("docs"), Vec::new(), None, ExportScope::Project);
    assert_eq!(plan.shown(), None);
    let target = plan.target(Path::new("docs.pdf"), &[]);
    assert_eq!(target, Err(CannotExport::NothingChosen));
}

#[test]
fn ticking_keeps_the_order_and_ignores_unknown_chapters() {
    let mut plan = plan(ExportScope::Chapter);
    plan.include(&path("two.odist"), true);
    plan.include(&path("part/end.odist"), true);
    plan.include(&path("unknown.odist"), true);
    assert_eq!(names(plan.included()), names(book().iter()));
    plan.include(&path("doc.odist"), false);
    assert_eq!(names(plan.included()), ["part/end.odist", "two.odist"]);
    plan.show(&path("two.odist"));
    plan.show(&path("unknown.odist"));
    plan.include_only_shown();
    assert_eq!(plan.only_chapter(), Some(&path("two.odist")));
    plan.include_all();
    assert_eq!(plan.included_count(), 3);
}

#[test]
fn a_pdf_holds_the_ticked_chapters_in_order() {
    let mut plan = plan(ExportScope::Project);
    plan.with_outline = false;
    let file = Path::new("out/Book.PDF");
    let Ok(ExportTarget::Pdf { file: into, plan }) = plan.target(file, &[]) else {
        panic!("no PDF");
    };
    assert_eq!(into, file);
    assert_eq!(plan.chapters, book());
    assert_eq!(plan.title, "docs");
    assert!(!plan.with_outline);
}

#[test]
fn a_file_with_another_ending_is_refused() {
    let mut plan = plan(ExportScope::Chapter);
    for name in ["book.md", "book", "book.pdf.txt"] {
        let problem = plan.target(Path::new(name), &[]).unwrap_err();
        assert_eq!(problem, CannotExport::OtherExtension(Format::Pdf));
        assert_eq!(problem.to_string(), "the file name must end in .pdf");
    }
    assert_eq!(Format::of_file(Path::new("a.JSON")), Some(Format::Json));
    assert_eq!(Format::of_file(Path::new("a.DOCX")), Some(Format::Word));
    assert_eq!(Format::of_file(Path::new("a.doc")), None);
}

#[test]
fn several_chapters_go_into_a_folder_with_the_folders_of_the_project() {
    let mut plan = plan(ExportScope::Project);
    plan.format = Format::Markdown;
    assert!(plan.makes_several_files());
    assert_eq!(plan.suggested_folder(), Path::new("work"));
    let files = files(plan.target(Path::new("out"), &[]));
    let folder = Path::new("out").join("docs Markdown");
    let expected = [
        folder.join("part").join("end.md"),
        folder.join("doc.md"),
        folder.join("two.md"),
    ];
    assert_eq!(paths(&files), expected);
    assert_eq!(files[0].chapter, path("part/end.odist"));
    assert_eq!(files[0].image_folder.as_deref(), Some("end-images"));
}

#[test]
fn a_markdown_chapter_with_pictures_gets_a_folder_unless_they_are_left_out() {
    let mut plan = plan(ExportScope::Chapter);
    plan.show(&path("part/end.odist"));
    plan.include_only_shown();
    plan.format = Format::Markdown;
    assert!(!plan.makes_several_files());
    assert_eq!(plan.suggested_folder(), Path::new("work/docs"));
    plan.set_has_pictures(&path("part/end.odist"), true);
    assert!(plan.makes_several_files());
    let inside = files(plan.target(Path::new("out"), &[]));
    let expected = Path::new("out").join("end Markdown").join("end.md");
    assert_eq!(paths(&inside), [expected]);
    plan.format = Format::Json;
    assert!(!plan.makes_several_files());
    plan.format = Format::Markdown;
    plan.with_images = false;
    assert!(!plan.makes_several_files());
    let single = files(plan.target(Path::new("out/The end.md"), &[]));
    assert_eq!(paths(&single), [Path::new("out/The end.md")]);
    assert_eq!(single[0].image_folder, None);
    plan.with_images = true;
    plan.set_has_pictures(&path("part/end.odist"), false);
    let single = files(plan.target(Path::new("out/The end.md"), &[]));
    assert_eq!(single[0].image_folder.as_deref(), Some("The end-images"));
}

#[test]
fn chapters_with_the_same_title_do_not_overwrite_each_other() {
    let mut plan = ExportPlan::default();
    let chapters = ["a.ODIST", "a.odist", "part/a.odist"].map(path).to_vec();
    plan.begin(Path::new("docs"), chapters, None, ExportScope::Project);
    plan.format = Format::Text;
    let folder = Path::new("docs text");
    let expected = [
        folder.join("a.txt"),
        folder.join("a 2.txt"),
        folder.join("part").join("a.txt"),
    ];
    assert_eq!(paths(&files(plan.target(Path::new(""), &[]))), expected);
}

#[test]
fn files_that_would_be_replaced_are_named() {
    let folder = Folder::new();
    let mut plan = plan(ExportScope::Project);
    plan.format = Format::Text;
    assert!(plan.files_to_replace(folder.path()).is_empty());
    folder.write("docs text/part/end.txt");
    folder.write("docs text/other.txt");
    folder.write("two.txt");
    let named = plan.files_to_replace(folder.path());
    assert_eq!(named, [Path::new("part").join("end.txt")]);
    let may_replace = |files: Vec<FileExport>| files.iter().map(|one| one.may_replace).collect();
    let confirmed: Vec<bool> = may_replace(files(plan.target(folder.path(), &named)));
    assert_eq!(confirmed, [true, false, false]);
    let unconfirmed: Vec<bool> = may_replace(files(plan.target(folder.path(), &[])));
    assert_eq!(unconfirmed, [false; 3]);
}

#[test]
fn names_that_differ_only_in_case_do_not_overwrite_each_other() {
    let mut plan = ExportPlan::default();
    let chapters = ["Part/Ä.odist", "part/ä.odist"].map(path).to_vec();
    plan.begin(Path::new("docs"), chapters, None, ExportScope::Project);
    plan.format = Format::Markdown;
    let files = files(plan.target(Path::new(""), &[]));
    let folder = Path::new("docs Markdown");
    let expected = [
        folder.join("Part").join("Ä.md"),
        folder.join("part").join("ä 2.md"),
    ];
    assert_eq!(paths(&files), expected);
    assert_eq!(files[1].image_folder.as_deref(), Some("ä 2-images"));
}

#[test]
fn names_windows_refuses_are_changed() {
    let mut plan = ExportPlan::default();
    let names = ["con/Why?.odist", "con/Why_.odist", "aux.odist"];
    let chapters = names.map(|name| ProjectPath::new(name).unwrap()).to_vec();
    plan.begin(Path::new("a?b"), chapters, None, ExportScope::Project);
    plan.format = Format::Text;
    let folder = Path::new("a_b text");
    let expected = [
        folder.join("con_").join("Why_.txt"),
        folder.join("con_").join("Why_ 2.txt"),
        folder.join("aux_.txt"),
    ];
    assert_eq!(paths(&files(plan.target(Path::new(""), &[]))), expected);
    plan.show(&path("aux.odist"));
    plan.include_only_shown();
    assert_eq!(plan.file_name(), "aux_.txt");
}

#[test]
fn the_last_folder_is_suggested_while_it_exists() {
    let folder = Folder::new();
    let mut plan = plan(ExportScope::Chapter);
    let wrong = plan.target(&folder.path().join("a.txt"), &[]);
    assert!(wrong.is_err());
    assert_eq!(plan.suggested_folder(), Path::new("work/docs"));
    plan.target(&folder.path().join("a.pdf"), &[]).unwrap();
    assert_eq!(plan.suggested_folder(), folder.path());
    let current = path("doc.odist");
    let scope = ExportScope::Project;
    plan.begin(Path::new("work/docs"), book(), Some(&current), scope);
    assert_eq!(plan.suggested_folder(), folder.path());
    drop(folder);
    assert_eq!(plan.suggested_folder(), Path::new("work/docs"));
}

#[test]
fn the_text_of_a_chapter_can_leave_the_pictures_out() {
    let asset = Asset::image("image/png", b"\x89PNG\r\n\x1a\nrest").unwrap();
    let picture = Picture {
        asset: asset.id(),
        pixel_width: 4,
        pixel_height: 3,
        description: "map".into(),
    };
    let image = from_markdown(b"text\n\n![map](map.png)", &mut |_| Some(picture.clone())).unwrap();
    let assets = Assets::from([(asset.id(), asset)]);
    let sheet = StyleSheet::default();
    let written = |format, folder| {
        text_of(
            format,
            &image.document,
            &sheet,
            &assets,
            folder,
            &Default::default(),
            Default::default(),
        )
    };
    let with = written(Format::Markdown, Some("One-images")).unwrap();
    assert!(with.contains("One-images/"), "{with}");
    let without = written(Format::Markdown, None).unwrap();
    assert!(!without.contains("images/"), "{without}");
    assert!(
        written(Format::Json, None)
            .unwrap()
            .contains("odist-document")
    );
    assert_eq!(written(Format::Pdf, None), None);
}

#[test]
fn a_preview_of_a_long_text_is_cut() {
    let short = "ä".repeat(6000);
    assert_eq!(preview_of(short.clone()), short);
    assert_eq!(preview_of(format!("{short}b")), format!("{short}…"));
}

#[test]
fn plain_text_is_written_for_txt() {
    let nodes = vec![Node::paragraph(Text::plain("The end."))];
    let document = Document::from_parts(DocumentParts::in_order(Id::generate(), nodes)).unwrap();
    let sheet = StyleSheet::default();
    let text = text_of(
        Format::Text,
        &document,
        &sheet,
        &Assets::new(),
        None,
        &Default::default(),
        Default::default(),
    );
    assert_eq!(text.unwrap(), "The end.\n");
}

#[test]
fn only_markdown_files_are_written_for_obsidian_and_know_their_folder() {
    let mut plan = plan(ExportScope::Project);
    assert!(!plan.for_obsidian);
    plan.for_obsidian = true;
    plan.format = Format::Markdown;
    let exports = files(plan.target(Path::new("out"), &[]));
    let root = Path::new("out").join(plan.folder_name());
    assert!(
        exports
            .iter()
            .all(|export| export.for_obsidian && export.root == root)
    );
    plan.format = Format::Text;
    let exports = files(plan.target(Path::new("out"), &[]));
    assert!(exports.iter().all(|export| !export.for_obsidian));
    plan.format = Format::Markdown;
    plan.include_only_shown();
    plan.with_images = false;
    let exports = files(plan.target(Path::new("out/One.md"), &[]));
    assert!(exports[0].for_obsidian);
    assert_eq!(exports[0].root, Path::new("out"));
}
