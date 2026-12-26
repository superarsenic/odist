use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder, text_in};
use gpui::TestAppContext;
use scribe_app::files::Project;
use scribe_core::{BlockPicture, StyleRef};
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
