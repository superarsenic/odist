use crate::boxes::in_a_large_window;
use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder, text_in};
use gpui::{TestAppContext, px, size};
use odist_app::files::Project;
use odist_store::StoreError;

const CHECKPOINT: &str = "Checkpoint saved";

impl Shelf {
    fn type_in(&mut self, text: &str) {
        self.cx.simulate_input(text);
        self.cx.run_until_parked();
    }

    fn wait_until_shown(&mut self, name: &'static str) {
        self.wait_for(name, |shelf| shelf.has(name));
    }
}

#[gpui::test]
fn the_styles_at_the_caret_are_named(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    assert!(shelf.has("Body text"));
    shelf.strike("alt-2");
    assert!(shelf.has("Heading 2") && !shelf.has("Body text"));
    shelf.strike("alt-0 ctrl-a");
    shelf.command("editor.character.apply.emphasis");
    assert!(shelf.has("Body text · Emphasis"));
    finish(&mut shelf);
}

#[gpui::test]
fn the_page_of_the_caret_is_told_only_with_pages(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    assert!(shelf.has("Page 1 of 1"));
    shelf.strike("ctrl-enter");
    assert!(shelf.has("Page 2 of 2"));
    shelf.strike("ctrl-home");
    assert!(shelf.has("Page 1 of 2"));
    shelf.strike("ctrl-alt-l");
    assert!(!shelf.has("Page 1 of 2") && !shelf.has("Page 1 of 1"));
    shelf.strike("ctrl-alt-l");
    assert!(shelf.has("Page 1 of 2"));
    finish(&mut shelf);
}

#[gpui::test]
fn a_checkpoint_is_confirmed_until_the_text_changes(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    assert!(shelf.has("Saved") && !shelf.has(CHECKPOINT));
    shelf.strike("ctrl-s");
    shelf.wait_until_shown(CHECKPOINT);
    shelf.type_in("more ");
    shelf.wait_until_saved();
    assert!(shelf.has("Saved") && !shelf.has(CHECKPOINT));
    shelf.type_in("and more ");
    shelf.strike("ctrl-s");
    shelf.wait_until_shown(CHECKPOINT);
    finish(&mut shelf);
}

#[gpui::test]
fn a_checkpoint_that_fails_is_not_confirmed_before_the_text_is_saved(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.break_disk(StoreError::DiskFull);
    shelf.type_in("x");
    shelf.strike("ctrl-s");
    shelf.wait_until_shown("Not saved");
    assert!(shelf.has("dot-failed") && !shelf.has(CHECKPOINT));
    shelf.repair_disk();
    shelf.type_in("y");
    shelf.strike("ctrl-s");
    shelf.wait_until_shown(CHECKPOINT);
    assert!(shelf.has("dot-saved") && !shelf.has("dot-failed"));
    finish(&mut shelf);
}

#[gpui::test]
fn a_checkpoint_in_a_shared_folder_is_reached_when_the_folder_has_the_text(
    cx: &mut TestAppContext,
) {
    let folder = TestFolder::new();
    folder.write("One", "");
    let mut shelf = Shelf::in_folders(&folder, true, cx);
    shelf.open_book(&folder);
    let has_reached = |shelf: &mut Shelf| {
        shelf.cx.read(|cx| {
            let chapter = shelf.project.read(cx).current().unwrap().read(cx);
            chapter.has_reached_checkpoint()
        })
    };
    shelf.write("text");
    shelf.wait_until_saved();
    assert!(!has_reached(&mut shelf));
    shelf.act(|project, _, cx| project.save_now(cx));
    shelf.wait_for("the checkpoint", has_reached);
    assert_eq!(text_in(&folder.chapter("One")), "text");
    shelf.act(Project::finish);
    shelf.wait_for("everything is closed", |shelf| shelf.is_finished());
}

#[gpui::test]
fn nothing_in_the_smallest_window_covers_the_zoom_controls(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_large_window(&folder, cx);
    shelf.strike("ctrl-a");
    shelf.command("editor.character.apply.emphasis");
    shelf.cx.simulate_resize(size(px(640.0), px(480.0)));
    let first = shelf.area("view.facingPages.toggle").unwrap();
    let last = shelf.area("view.zoomFitWidth").unwrap();
    let styles = shelf.area("Body text · Emphasis").unwrap();
    let page = shelf.area("Page 1 of 1").unwrap();
    assert!(styles.right() <= page.left());
    assert!(page.right() <= first.left());
    assert!(shelf.area("dot-saved").unwrap().left() >= last.right());
    finish(&mut shelf);
}
