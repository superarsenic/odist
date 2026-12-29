use crate::import::DOT;
use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::{App, TestAppContext, px, size};
use odist_app::files::{ExportEnd, Project, ProjectEvent};
use odist_app::window::ExportDialog;
use odist_core::edit::ChapterDetails;
use odist_core::{Document, Id, PageSetup};
use odist_interchange::{Assets, assets_used_by};
use odist_workspace::{
    ChapterContents, ExportPlan, ExportScope, ExportTarget, Format, ProjectPath,
};
use std::path::{Path, PathBuf};

const DIALOG: &str = "export-dialog";

impl Shelf {
    pub fn plan_all(&mut self, format: Format) -> ExportPlan {
        self.cx.read(|cx| {
            let project = self.project.read(cx);
            let (folder, chapters) = (project.folder().unwrap(), project.chapters().to_vec());
            let mut plan = ExportPlan::default();
            plan.format = format;
            plan.begin(folder, chapters, None, ExportScope::Project);
            plan
        })
    }

    pub fn write_out(&mut self, target: ExportTarget) -> ExportEnd {
        let project = self.project.clone();
        match target {
            ExportTarget::Pdf { file, plan } => self.cx.update(|_, cx| {
                project.update(cx, |project, cx| project.export_pdf(file, plan, false, cx))
            }),
            ExportTarget::Office { file, kind, plan } => self.cx.update(|_, cx| {
                project.update(cx, |project, cx| {
                    project.export_office(file, kind, plan, false, cx)
                })
            }),
            ExportTarget::Files(files) => {
                let writing = self.cx.update(|_, cx| {
                    project.update(cx, |project, cx| {
                        project.export_files(files, "the book".into(), cx)
                    })
                });
                self.finish_task(writing)
            }
        }
    }

    fn export_window<R>(&mut self, look: impl FnOnce(&ExportDialog, &App) -> R) -> R {
        let main = self.main_window();
        self.cx
            .read(|cx| look(main.read(cx).export_window().unwrap().read(cx), cx))
    }

    fn shown_and_ticked(&mut self) -> (String, usize) {
        self.export_window(|dialog, _| {
            let plan = dialog.plan();
            let shown = plan.shown().unwrap().title().to_owned();
            (shown, plan.included_count())
        })
    }

    fn wait_for_sight_of(&mut self, name: &'static str) {
        self.wait_for(name, |shelf| shelf.has(name));
    }

    pub fn wait_until_closed(&mut self) {
        self.wait_for("the export window closes", |shelf| !shelf.has(DIALOG));
    }

    pub fn is_exporting(&mut self) -> bool {
        self.cx
            .read(|cx| self.project.read(cx).export_status().is_some())
    }
}

fn read(file: &Path) -> String {
    std::fs::read_to_string(file).unwrap()
}

#[gpui::test]
fn open_and_closed_chapters_are_written_as_they_are_now(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "kept");
    folder.write("Two", "closed");
    let mut shelf = Shelf::new(&folder, cx);
    shelf.open_book(&folder);
    shelf.write("just typed ");
    let mut plan = shelf.plan_all(Format::Text);
    let target = plan.target(&folder.0, &[]).unwrap();
    assert_eq!(shelf.write_out(target), Ok(()));
    let written = folder.0.join(plan.folder_name());
    assert_eq!(
        read(&written.join("One.txt")),
        format!("{}\n", shelf.text())
    );
    assert!(shelf.text().contains("just typed"));
    assert_eq!(read(&written.join("Two.txt")), "closed\n");
    assert!(
        shelf
            .messages()
            .iter()
            .any(|text| text == "Exported the book")
    );

    let again = plan.target(&folder.0, &[]).unwrap();
    let refused = shelf.write_out(again).unwrap_err();
    assert!(refused.contains("exists already"), "{refused}");
    shelf.open("Two");
    assert_eq!(shelf.text(), "closed");
    shelf.finish_and_wait();
}

#[gpui::test]
fn open_and_closed_chapters_are_written_with_all_changes_accepted(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "first");
    folder.write("Two", "second");
    let mut shelf = Shelf::in_main_window(&folder, cx);
    shelf.open_book(&folder);
    shelf.command("app.extensions.review");
    for name in ["Two", "One"] {
        shelf.open(name);
        shelf.command("editor.change.track");
        shelf.strike("ctrl-a");
        shelf.cx.simulate_input("new");
        assert!(shelf.written().len() > "new".len(), "nothing was tracked");
    }
    shelf.close();
    shelf.open("Two");
    let mut plan = shelf.plan_all(Format::Text);
    let target = plan.target(&folder.0, &[]).unwrap();
    assert_eq!(shelf.write_out(target), Ok(()));
    let written = folder.0.join(plan.folder_name());
    assert_eq!(read(&written.join("One.txt")), "new\n");
    assert_eq!(read(&written.join("Two.txt")), "new\n");
    shelf.finish_and_wait();
}

#[gpui::test]
fn a_chapter_that_has_gone_stops_the_export_and_is_named(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "text");
    folder.write("Two", "closed");
    let mut shelf = Shelf::new(&folder, cx);
    shelf.open_book(&folder);
    let mut plan = shelf.plan_all(Format::Text);
    std::fs::remove_file(folder.chapter("Two")).unwrap();
    let target = plan.target(&folder.0, &[]).unwrap();
    let stopped = shelf.write_out(target).unwrap_err();
    assert!(
        stopped.contains("“Two”") && stopped.contains("One.txt"),
        "{stopped}"
    );
    shelf.finish_and_wait();
}

#[gpui::test]
fn a_pdf_is_written_in_the_background_one_at_a_time(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "text");
    folder.write("Two", "closed");
    let mut shelf = Shelf::new(&folder, cx);
    shelf.open_book(&folder);
    let file = folder.0.join("book.pdf");
    let mut plan = shelf.plan_all(Format::Pdf);
    let target = plan.target(&file, &[]).unwrap();
    assert_eq!(shelf.write_out(target.clone()), Ok(()));
    assert!(shelf.is_exporting());
    assert!(
        shelf
            .write_out(target)
            .unwrap_err()
            .contains("Another export")
    );
    shelf.wait_for("the PDF is written", |shelf| !shelf.is_exporting());
    assert!(std::fs::read(&file).unwrap().starts_with(b"%PDF"));
    assert!(
        shelf
            .messages()
            .iter()
            .any(|text| text == "Exported book.pdf")
    );

    plan.include(&ProjectPath::new("One.odist").unwrap(), false);
    std::fs::remove_file(folder.chapter("Two")).unwrap();
    let target = plan.target(&file, &[]).unwrap();
    assert_eq!(shelf.write_out(target), Ok(()));
    let problem = shelf.wait_for_problem();
    assert_eq!(problem.title, "The export failed");
    assert!(problem.text.contains("“Two”") && !shelf.is_exporting());
    shelf.finish_and_wait();
}

fn with_two_chapters(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    folder.write("Two", "closed");
    let shelf = in_a_chapter(folder, cx);
    shelf.cx.simulate_resize(size(px(1300.0), px(850.0)));
    shelf
}

#[gpui::test]
fn the_window_previews_the_chosen_format_and_exports_the_ticked_chapters(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    std::fs::create_dir_all(folder.book().join("part")).unwrap();
    folder.write("part/End", "The end.");
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.cx.simulate_resize(size(px(1300.0), px(850.0)));
    shelf.open("One");
    shelf.strike("alt-1");
    shelf.command("workspace.exportChapter");
    assert_eq!(shelf.shown_and_ticked(), ("One".into(), 1));
    assert!(shelf.has("1 chapter") && shelf.has("export-title-One"));
    shelf.wait_for_sight_of("export-1 page");
    assert!(
        shelf.export_window(|dialog, cx| dialog.pages().read(cx).is_page_as_wide_as_the_view())
    );
    shelf.strike("x");
    assert_eq!(shelf.written(), "text");

    shelf.point_and_click("export-format-Markdown");
    shelf.wait_for_sight_of("export-text-# text\n");
    assert!(!shelf.has("export-1 page"));
    shelf.point_and_click("export-include-End");
    assert_eq!(shelf.shown_and_ticked(), ("One".into(), 2));
    shelf.point_and_click("export-chapter-End");
    shelf.wait_for_sight_of("export-text-The end.\n");
    assert_eq!(shelf.shown_and_ticked(), ("End".into(), 2));

    shelf.will_choose(folder.0.clone());
    shelf.point_and_click("Export…");
    shelf.wait_until_closed();
    assert!(shelf.is_text_focused());
    let project = folder.book().file_name().unwrap().to_owned();
    let name = format!("{} Markdown", project.to_str().unwrap());
    assert!(shelf.messages().contains(&format!("Exported {name}")));
    let written = folder.0.join(name);
    assert_eq!(read(&written.join("One.md")), "# text\n");
    assert_eq!(read(&written.join("part").join("End.md")), "The end.\n");

    shelf.command("workspace.exportChapter");
    shelf.wait_for_sight_of("export-text-# text\n");
    assert_eq!(shelf.shown_and_ticked(), ("One".into(), 1));
    shelf.strike("escape");
    assert!(!shelf.has(DIALOG));
    finish(&mut shelf);
}

#[gpui::test]
fn files_in_the_folder_are_replaced_only_after_asking(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_two_chapters(&folder, cx);
    let project = folder.book().file_name().unwrap().to_owned();
    let target = folder.0.join(format!("{} text", project.to_str().unwrap()));
    std::fs::create_dir_all(&target).unwrap();
    let (first, second) = (target.join("One.txt"), target.join("Two.txt"));
    std::fs::write(&first, "old").unwrap();
    shelf.command("workspace.exportProject");
    assert!(shelf.has("2 chapters in one file"));
    shelf.point_and_click("export-format-Plain text");
    shelf.will_choose(folder.0.clone());
    shelf.point_and_click("Export…");
    shelf.wait_for_sight_of("export-question");
    shelf.point_and_click("Don’t replace");
    assert!(shelf.has(DIALOG) && !shelf.has("export-question"));
    assert_eq!(read(&first), "old");
    assert!(!second.exists());

    shelf.will_choose(folder.0.clone());
    shelf.strike("enter");
    shelf.wait_for_sight_of("export-question");
    shelf.point_and_click("Replace");
    shelf.wait_until_closed();
    assert_eq!(
        (read(&first).as_str(), read(&second).as_str()),
        ("text\n", "closed\n")
    );
    finish(&mut shelf);
}

#[gpui::test]
fn the_window_works_from_the_keyboard_and_stays_open_when_an_export_fails(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_two_chapters(&folder, cx);
    shelf.command("workspace.exportChapter");
    shelf.strike("space");
    assert!(shelf.has("Choose at least one chapter"));
    shelf.will_choose(folder.0.join("none.pdf"));
    shelf.strike("enter");
    shelf.point_and_click("Export…");
    assert!(!folder.0.join("none.pdf").exists() && shelf.has(DIALOG));
    shelf.strike("down space");
    assert_eq!(shelf.shown_and_ticked(), ("Two".into(), 1));
    shelf.strike("enter");
    shelf.wait_until_closed();
    shelf.wait_for("the PDF is written", |shelf| !shelf.is_exporting());
    assert!(folder.0.join("none.pdf").exists());

    shelf.command("workspace.exportChapter");
    shelf.will_choose(folder.0.join("One.txt"));
    shelf.strike("enter");
    shelf.wait_for_sight_of("error");
    assert!(shelf.has(DIALOG) && !folder.0.join("One.txt").exists());
    shelf.strike("shift-tab shift-tab shift-tab down down down");
    assert!(!shelf.has("error"));
    shelf.wait_for_sight_of("export-text-text\n");
    shelf.will_choose(folder.0.join("missing").join("One"));
    shelf.strike("down enter");
    shelf.wait_until_closed();
    assert_eq!(read(&folder.0.join("missing").join("One.txt")), "text\n");
    finish(&mut shelf);
}

#[gpui::test]
fn a_name_without_an_ending_gets_one_and_never_replaces_a_file_unasked(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_two_chapters(&folder, cx);
    let file = folder.beside("Draft 2.0.txt", "old");
    shelf.command("workspace.exportChapter");
    shelf.point_and_click("export-format-Plain text");
    shelf.will_choose(folder.0.join("Draft 2.0"));
    shelf.point_and_click("Export…");
    shelf.wait_for_sight_of("export-question");
    assert_eq!(read(&file), "old");
    shelf.point_and_click("Replace");
    shelf.wait_until_closed();
    assert_eq!(read(&file), "text\n");
    finish(&mut shelf);
}

#[gpui::test]
fn a_chapter_that_cannot_be_read_says_so_in_the_preview(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_two_chapters(&folder, cx);
    std::fs::write(folder.chapter("Two"), "damaged").unwrap();
    shelf.command("workspace.exportProject");
    shelf.strike("down");
    shelf.wait_for_sight_of("export-preview-problem");
    shelf.strike("up");
    shelf.wait_for_sight_of("export-1 page");
    assert!(!shelf.has("export-preview-problem"));
    shelf.strike("escape");
    finish(&mut shelf);
}

#[gpui::test]
fn the_preview_of_a_long_chapter_scrolls_by_keyboard(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("Two", &"A long line of text. ".repeat(2_000));
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.command("workspace.exportChapter");
    shelf.strike("down");
    shelf.wait_for("all pages are counted", |shelf| {
        shelf.export_window(|dialog, cx| dialog.pages().read(cx).page_count() > Some(5))
    });
    let top = |shelf: &mut Shelf| shelf.export_window(|dialog, cx| dialog.pages().read(cx).top());
    assert_eq!(top(&mut shelf), 0.0);
    shelf.strike("tab pagedown");
    let after_one = top(&mut shelf);
    shelf.strike("end");
    assert!(after_one > 0.0 && top(&mut shelf) > after_one);
    shelf.strike("home");
    assert_eq!(top(&mut shelf), 0.0);
    shelf.strike("escape");
    finish(&mut shelf);
}

#[gpui::test]
fn exported_chapters_carry_their_images_and_come_back(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.beside("map.png", DOT);
    let source = folder.beside("Map.md", "![Map](map.png)\n");
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.import(&[&source]);
    shelf.wait_for_title(Some("Map"));
    shelf.wait_until_saved();
    let original = shelf.view(|view, _, _| view.page().document().clone());

    shelf.command("workspace.exportChapter");
    shelf.point_and_click("export-format-Markdown");
    shelf.wait_for_sight_of("In a new folder “Map Markdown”");
    shelf.point_and_click("Include the images");
    assert!(shelf.has("1 chapter"));
    shelf.point_and_click("Include the images");
    shelf.will_choose(folder.0.clone());
    shelf.point_and_click("Export…");
    shelf.wait_until_closed();
    let markdown = folder.0.join("Map Markdown").join("Map.md");
    let images = std::fs::read_dir(folder.0.join("Map Markdown").join("Map-images")).unwrap();
    let images: Vec<_> = images.map(|image| image.unwrap().path()).collect();
    assert_eq!(std::fs::read(&images[0]).unwrap(), DOT);

    shelf.command("workspace.exportChapter");
    shelf.point_and_click("export-format-JSON");
    let json = folder.0.join("Whole.json");
    shelf.will_choose(json.clone());
    shelf.point_and_click("Export…");
    shelf.wait_until_closed();
    for (file, title) in [(&markdown, "Map 2"), (&json, "Whole")] {
        shelf.import(&[file]);
        shelf.wait_for_title(Some(title));
        let read = shelf.view(|view, _, _| view.page().document().clone());
        assert_eq!(assets_used_by(&read), assets_used_by(&original));
        assert!(title == "Map 2" || read.with_id(original.id()) == original);
        shelf.wait_for("the image is shown", |shelf| {
            shelf.view(|view, _, _| view.pictures_ready()) == 1
        });
    }
    finish(&mut shelf);
}

#[gpui::test]
fn a_pdf_names_the_title_and_authors_of_its_chapter_and_the_language(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_two_chapters(&folder, cx);
    shelf.act(|project: &mut Project, _, cx| project.choose_language("fr", cx));
    let wanted = ChapterDetails {
        title: "T".into(),
        author: "A".into(),
        own: Vec::new(),
    };
    shelf.view(|view, window, cx| {
        view.with_page(window, cx, |page| page.set_details(&wanted).unwrap());
    });
    shelf.command("workspace.exportChapter");
    shelf.will_choose(folder.0.join("details.pdf"));
    shelf.strike("enter");
    shelf.wait_until_closed();
    shelf.wait_for("the PDF is written", |shelf| !shelf.is_exporting());
    let pdf = std::fs::read(folder.0.join("details.pdf")).unwrap();
    let pdf = String::from_utf8_lossy(&pdf).into_owned();
    for entry in ["/Title(T)", "/Author(A)", "/Lang(fr)", "/CreationDate"] {
        assert!(pdf.contains(entry), "{entry}");
    }
    finish(&mut shelf);
}

#[gpui::test]
fn the_program_ends_while_a_pdf_is_written_and_leaves_no_half_file(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", &"A long line of text. ".repeat(20_000));
    let mut shelf = Shelf::new(&folder, cx);
    shelf.open_book(&folder);
    let file = folder.0.join("book.pdf");
    let target = shelf.plan_all(Format::Pdf).target(&file, &[]).unwrap();
    assert_eq!(shelf.write_out(target), Ok(()));
    assert!(shelf.is_exporting());
    shelf.finish_and_wait();
    let is_whole = |bytes: Vec<u8>| bytes.starts_with(b"%PDF") && bytes.ends_with(b"%%EOF");
    assert!(std::fs::read(&file).map_or(true, is_whole));
}

#[gpui::test]
fn the_number_of_pages_appears_in_a_preview_that_was_drawn_empty(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_two_chapters(&folder, cx);
    shelf.command("workspace.exportProject");
    shelf.wait_for_sight_of("export-1 page");
    let pages = shelf.export_window(|dialog, _| dialog.pages().clone());
    shelf
        .cx
        .update(|_, cx| pages.update(cx, |pages, cx| pages.clear(cx)));
    assert!(!shelf.has("export-1 page"));
    let contents = ChapterContents {
        had_changes: false,
        document: Document::empty(Id::generate()),
        assets: Assets::new(),
    };
    let project = shelf.project.clone();
    shelf.cx.update(|_, cx| {
        let styles = project.read(cx).shared_styles().clone();
        let setup = PageSetup::default();
        pages.update(cx, |pages, cx| pages.show(contents, &setup, &styles, cx));
    });
    assert!(shelf.has("export-1 page"));
    shelf.strike("escape");
    finish(&mut shelf);
}

#[gpui::test]
fn markdown_is_written_for_obsidian_when_it_is_chosen(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("Two", "a == b");
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.cx.simulate_resize(size(px(1300.0), px(850.0)));
    shelf.open("Two");
    shelf.command("workspace.exportChapter");
    assert!(!shelf.has("Write for Obsidian"));
    shelf.point_and_click("export-format-Plain text");
    assert!(!shelf.has("Write for Obsidian"));
    shelf.point_and_click("export-format-Markdown");
    shelf.wait_for_sight_of("export-text-a == b\n");
    assert!(!shelf.export_window(|dialog, _| dialog.plan().for_obsidian));
    shelf.point_and_click("Include the images");
    shelf.strike("tab space");
    shelf.release("space");
    assert!(shelf.export_window(|dialog, _| dialog.plan().for_obsidian));
    shelf.wait_for_sight_of("export-text-a \\=\\= b\n");
    let file = folder.0.join("Two.md");
    shelf.will_choose(file.clone());
    shelf.point_and_click("Export…");
    shelf.wait_until_closed();
    assert_eq!(read(&file), "a \\=\\= b\n");
    finish(&mut shelf);
}

#[gpui::test]
fn printing_makes_a_pdf_of_the_chapter_and_keeps_only_the_last_one(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_two_chapters(&folder, cx);
    let place = shelf
        .cx
        .read(|cx| shelf.project.read(cx).computer().folders.data())
        .join("Print");
    let made = || -> Vec<PathBuf> {
        let folders = std::fs::read_dir(&place).into_iter().flatten().flatten();
        let files = folders.flat_map(|folder| std::fs::read_dir(folder.path()).unwrap());
        files.map(|file| file.unwrap().path()).collect()
    };
    let current = shelf
        .cx
        .read(|cx| shelf.project.read(cx).current_place(cx).unwrap());
    let mut former = None;
    for _ in 0..2 {
        shelf.command("workspace.print");
        shelf.wait_for("the pages are handed over", |shelf| {
            let files = made();
            files != former.iter().cloned().collect::<Vec<_>>()
                && files
                    .iter()
                    .any(|file| shelf.has_heard(&ProjectEvent::ReadyToPrint(file.clone())))
        });
        let files = made();
        assert_eq!(files.len(), 1);
        assert_eq!(
            files[0].file_stem().unwrap().to_str(),
            Some(current.title())
        );
        assert!(std::fs::read(&files[0]).unwrap().starts_with(b"%PDF"));
        former = files.into_iter().next();
    }
    assert!(!shelf.has(DIALOG) && !shelf.has_problem());
    finish(&mut shelf);
}
