use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder, text_in};
use gpui::TestAppContext;
use odist_app::files::{Project, ProjectEvent};
use odist_core::{BlockPicture, StyleRef};
use std::path::PathBuf;

pub const DOT: &[u8] = include_bytes!("data/dot.png");

impl TestFolder {
    pub fn beside(&self, name: &str, content: impl AsRef<[u8]>) -> PathBuf {
        let file = self.0.join(name);
        std::fs::write(&file, content).unwrap();
        file
    }
}

impl Shelf {
    pub fn import(&mut self, files: &[&PathBuf]) {
        for file in files {
            self.will_choose((*file).clone());
        }
        self.act(Project::choose_chapters_to_import);
    }

    fn chapter_count(&mut self) -> usize {
        self.cx.read(|cx| self.project.read(cx).chapters().len())
    }
}

#[gpui::test]
fn a_markdown_file_becomes_a_chapter_with_the_images_beside_it(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.beside("a map.png", DOT);
    let text = "# One\n\n![Map](a%20map.png)\n\n**text**\n";
    let file = folder.beside("First part.md", text);
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.will_choose(file);
    shelf.command("workspace.importChapter");
    shelf.wait_for_title(Some("First part"));
    let (count, style, pictures) = shelf.view(|view, _, _| {
        let document = view.page().document();
        let pictures = document
            .blocks()
            .filter(|node| BlockPicture::of(node).is_some());
        let style = document.block_at(0).unwrap().style;
        (document.block_count(), style, pictures.count())
    });
    assert_eq!((count, style, pictures), (3, StyleRef::Heading(1), 1));
    shelf.wait_for("the image is shown", |shelf| {
        shelf.view(|view, _, _| view.pictures_ready()) == 1
    });
    assert!(shelf.has("Saved") && !shelf.has("problem-text"));
    let before = shelf.written();
    shelf.strike("ctrl-z");
    assert_eq!(shelf.written(), before);
    shelf.cx.simulate_input("Mine ");
    finish(&mut shelf);
    assert!(text_in(&folder.chapter("First part")).starts_with("Mine One"));
    assert_eq!(text_in(&folder.chapter("One")), "text");
}

#[gpui::test]
fn several_files_are_imported_at_once_and_missing_images_are_named(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let first = folder.beside("One.md", "first");
    let text = "two ![lost](gone.png) ![web](https://example.org/x.png) ![out](/etc/x.png)\n";
    let second = folder.beside("second.MARKDOWN", text);
    let mut shelf = Shelf::new(&folder, cx);
    folder.write("One", "text");
    shelf.open_book(&folder);
    shelf.import(&[&first, &second]);
    let problem = shelf.wait_for_problem();
    assert_eq!(problem.title, "Imported without some images");
    let lines = problem.text.lines().last();
    assert_eq!(lines, Some("second.MARKDOWN: gone.png, /etc/x.png"));
    shelf.wait_for("both are listed", |shelf| shelf.chapter_count() == 3);
    assert_eq!(shelf.text(), "two lost web out");
    shelf.finish_and_wait();
    assert_eq!(text_in(&folder.chapter("One 2")), "first");
}

#[gpui::test]
fn a_file_that_cannot_be_read_does_not_stop_the_others(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "text");
    let bad = folder.beside("bad.md", b"\xFF\xFE");
    let broken = folder.beside("broken.json", "{}");
    let good = folder.beside("good.md", "good");
    let mut shelf = Shelf::new(&folder, cx);
    shelf.open_book(&folder);
    shelf.import(&[&bad, &broken]);
    let problem = shelf.wait_for_problem();
    assert_eq!(problem.title, "Some files were not imported");
    assert!(problem.text.contains("“bad.md”") && problem.text.contains("“broken.json”"));
    assert_eq!((shelf.chapter_count(), shelf.text().as_str()), (1, "text"));
    shelf.import(&[&bad, &good]);
    let problem = shelf.wait_for_problem();
    assert_eq!(problem.text.lines().count(), 1);
    shelf.wait_for("the good one is listed", |shelf| shelf.chapter_count() == 2);
    assert_eq!(shelf.text(), "good");
    shelf.finish_and_wait();
}

#[gpui::test]
fn the_welcome_screen_makes_a_project_from_files(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let first = folder.beside("The long road.md", "# One\n\ntext\n");
    let second = folder.beside("Notes.md", "# Two\n");
    let mut shelf = in_a_chapter(&folder, cx);
    let import = |shelf: &mut Shelf, name: &str, files: &[&PathBuf]| {
        shelf.command("app.welcome");
        shelf.point_and_click("project-name");
        shelf.cx.simulate_input(name);
        for file in files {
            shelf.will_choose((*file).clone());
        }
        shelf.point_and_click("Import…");
        shelf.point_and_click("Word, LibreOffice, Markdown, JSON…");
    };
    import(&mut shelf, "", &[&first, &second]);
    shelf.enter_project("The long road");
    shelf.wait_for("both chapters are there", |shelf| {
        shelf.chapter_count() == 2
    });
    import(&mut shelf, "Novel", &[&second]);
    shelf.enter_project("Novel");
    shelf.wait_for_title(Some("Notes"));
    assert_eq!(shelf.chapter_count(), 1);
    import(&mut shelf, "Novel", &[&first]);
    assert!(shelf.has("error"));
    shelf.strike("escape");
    shelf.will_choose(first);
    shelf.command("workspace.importProject");
    shelf.enter_project("The long road 2");
    finish(&mut shelf);
}

#[gpui::test]
fn files_that_cannot_be_read_make_no_project(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let broken = folder.beside("Broken.docx", "no file of Word");
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.will_choose(broken);
    shelf.command("workspace.importProject");
    shelf.wait_for("the problem is told", |shelf| shelf.has_problem());
    let entered = shelf
        .cx
        .read(|cx| shelf.project.read(cx).folder().unwrap().to_owned());
    assert_eq!(entered, folder.book());
    let made = shelf
        .cx
        .read(|cx| shelf.project.read(cx).recent_projects().len());
    assert_eq!(made, 1);
    finish(&mut shelf);
}

#[gpui::test]
fn a_vault_becomes_a_project_with_a_report(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let vault = folder.0.join("My.World");
    std::fs::create_dir_all(vault.join("Places")).unwrap();
    std::fs::write(vault.join("Start.md"), "See [[Port]]\n").unwrap();
    std::fs::write(vault.join("Places/Port.md"), "---\nmood: calm\n---\nSea\n").unwrap();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.command("app.welcome");
    shelf.will_choose(vault.clone());
    shelf.point_and_click("Import…");
    shelf.point_and_click("Obsidian vault…");
    shelf.enter_project("My.World");
    shelf.wait_for_title(Some("Import report"));
    assert_eq!(shelf.chapter_count(), 3);
    assert!(shelf.text().contains("Properties left out: mood"));
    shelf.will_choose(vault);
    shelf.command("workspace.importVault");
    shelf.enter_project("My.World 2");
    shelf.will_choose(folder.0.join("Nowhere"));
    shelf.command("workspace.importVault");
    let problem = shelf.wait_for_problem();
    assert_eq!(problem.title, "The vault was not imported");
    finish(&mut shelf);
}

#[gpui::test]
fn the_import_of_a_vault_can_be_stopped(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let vault = folder.0.join("Large");
    std::fs::create_dir(&vault).unwrap();
    std::fs::write(vault.join("One.md"), "text\n").unwrap();
    let mut shelf = in_a_chapter(&folder, cx);
    let project = shelf.project.clone();
    let made = folder.0.join("Odist/Stopped");
    let chosen = ProjectEvent::VaultChosen {
        vault,
        folder: made.clone(),
    };
    shelf
        .cx
        .update(|_, cx| project.update(cx, |_, cx| cx.emit(chosen)));
    shelf.cx.simulate_keystrokes("escape");
    shelf.wait_for("the import ends", |shelf| !shelf.has("vault-status"));
    assert!(!made.exists());
    let left = std::fs::read_dir(folder.0.join("Odist"));
    assert_eq!(left.map_or(0, Iterator::count), 0);
    assert_eq!(shelf.title().as_deref(), Some("One"));
    assert!(!shelf.has_problem());
    finish(&mut shelf);
}
