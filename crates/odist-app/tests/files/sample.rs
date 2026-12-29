use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::{TestAppContext, px, size};
use odist_core::{Node, NodeKind, Position, Selection, StyleRef};

const FIRST: &str = "1 Start here";
const TABLES: &str = "4 Tables";

fn in_the_sample(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    let mut shelf = in_a_chapter(folder, cx);
    shelf.cx.simulate_resize(size(px(1300.0), px(850.0)));
    shelf.command("workspace.openSample");
    shelf.enter_project("Sample project");
    shelf.wait_for_title(Some(FIRST));
    shelf
}

#[gpui::test]
fn what_the_sample_asks_the_reader_to_try_works(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_the_sample(&folder, cx);
    shelf.strike("ctrl-p");
    shelf.cx.simulate_input("tab");
    shelf.strike("enter");
    shelf.wait_for_title(Some(TABLES));
    assert!(shelf.written().contains("259.00"));
    shelf.view(|view, window, cx| {
        view.with_page(window, cx, |page| {
            let mut paragraphs = page.document().blocks();
            let is_amount = |text: &str| text == "25";
            let amount = paragraphs
                .find(|node| node.text().is_some_and(|text| is_amount(text.as_str())))
                .unwrap()
                .id;
            page.select(Selection {
                anchor: Position::new(amount, 0),
                caret: Position::new(amount, 2),
            });
            page.write(None, "50").unwrap();
        });
    });
    let written = shelf.written();
    assert!(written.contains("60.00") && written.contains("289.00"));
    shelf.strike("ctrl-1");
    shelf.wait_for_title(Some(FIRST));
    shelf.strike("ctrl-tab");
    shelf.wait_for_title(Some("2 Writing and formatting"));
    finish(&mut shelf);
}

#[gpui::test]
fn the_whole_sample_is_exported_and_a_part_of_it_comes_back(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_the_sample(&folder, cx);
    shelf.command("workspace.exportProject");
    assert!(shelf.has("10 chapters in one file"));
    let pdf = folder.0.join("sample.pdf");
    shelf.will_choose(pdf.clone());
    shelf.strike("enter");
    shelf.wait_until_closed();
    shelf.wait_for("the PDF is written", |shelf| !shelf.is_exporting());
    assert!(std::fs::read(&pdf).unwrap().starts_with(b"%PDF"));
    assert!(!shelf.has_problem());

    let word = folder.0.join("book.docx");
    shelf.command("workspace.exportProject");
    shelf.point_and_click("export-format-Word");
    shelf.will_choose(word.clone());
    shelf.point_and_click("Export…");
    shelf.wait_until_closed();
    shelf.wait_for("the Word file is written", |shelf| !shelf.is_exporting());
    assert!(std::fs::read(&word).unwrap().starts_with(b"PK"));
    assert!(!shelf.has_problem());
    if let Some(samples) = std::env::var_os("ODIST_SAMPLES") {
        std::fs::copy(&word, std::path::Path::new(&samples).join("sample.docx")).unwrap();
    }

    let open_document = folder.0.join("book.odt");
    shelf.command("workspace.exportProject");
    shelf.point_and_click("export-format-LibreOffice");
    shelf.will_choose(open_document.clone());
    shelf.point_and_click("Export…");
    shelf.wait_until_closed();
    shelf.wait_for("the file is written", |shelf| !shelf.is_exporting());
    let bytes = std::fs::read(&open_document).unwrap();
    assert!(bytes[30..].starts_with(b"mimetypeapplication/vnd.oasis.opendocument.text"));
    assert!(!shelf.has_problem());
    if let Some(samples) = std::env::var_os("ODIST_SAMPLES") {
        std::fs::write(std::path::Path::new(&samples).join("sample.odt"), &bytes).unwrap();
    }

    for (file, title) in [(&word, "book"), (&open_document, "book 2")] {
        shelf.import(&[file]);
        shelf.wait_for_title(Some(title));
        assert!(!shelf.has_problem());
        let (headings, tables, pictures) = shelf.view(|view, _, _| {
            let count = |wanted: fn(&Node) -> bool| {
                let document = view.page().document();
                let roots = document.roots().iter().filter_map(|id| document.node(*id));
                roots.filter(|node| wanted(node)).count()
            };
            (
                count(|node| matches!(node.style, StyleRef::Title | StyleRef::Heading(_))),
                count(|node| node.kind == NodeKind::Table),
                count(|node| node.kind == NodeKind::Image),
            )
        });
        assert_eq!((headings, tables, pictures), (51, 7, 1));
    }

    shelf.command("workspace.exportProject");
    shelf.point_and_click("export-format-Markdown");
    shelf.will_choose(folder.0.clone());
    shelf.point_and_click("Export…");
    shelf.wait_until_closed();
    assert!(!shelf.has_problem());
    let written = folder.0.join("Sample project Markdown");
    let chapters = std::fs::read_dir(&written).unwrap();
    let is_text = |name: std::path::PathBuf| name.extension().is_some_and(|end| end == "md");
    assert_eq!(
        chapters
            .filter(|one| is_text(one.as_ref().unwrap().path()))
            .count(),
        12
    );

    shelf.import(&[&written.join("5 Pictures, links and footnotes.md")]);
    shelf.wait_for_title(Some("5 Pictures, links and footnotes 2"));
    assert!(!shelf.has_problem());
    finish(&mut shelf);
}
