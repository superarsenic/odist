use crate::boxes::in_a_large_window;
use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::TestAppContext;
use odist_app::editor::EditorCommand;
use odist_core::{BlockPicture, Position, Selection};
use odist_interchange::assets_used_by;
use odist_store::DocumentStore;

const DOT: &[u8] = include_bytes!("data/dot.png");
const FIELD: &str = "label-field";

impl Shelf {
    fn insert_from(&mut self, folder: &TestFolder, command: &'static str) {
        let file = folder.0.join("map.png");
        std::fs::write(&file, DOT).unwrap();
        self.will_choose(file);
        let earlier = self.view(|view, _, _| view.page().revision());
        self.command(command);
        self.wait_for("the image is inserted", |shelf| {
            shelf.view(|view, _, _| view.page().revision()) != earlier
        });
    }

    fn put_caret_on(&mut self, block: usize) {
        self.view(|view, window, cx| {
            view.with_page(window, cx, |page| {
                let id = page.document().block_at(block).unwrap().id;
                page.select(Selection::at(Position::new(id, 0)));
            });
        });
        self.cx.run_until_parked();
    }

    fn description(&mut self) -> Option<String> {
        self.view(|view, _, _| {
            let page = view.page();
            page.description_of(page.chosen_picture()?)
        })
    }
}

#[gpui::test]
fn a_chosen_image_is_inserted_and_kept_in_the_chapter(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    let path = folder.chapter("One");
    shelf.insert_from(&folder, "editor.image.insert");
    shelf.wait_for("the image is shown", |shelf| {
        shelf.view(|view, _, _| view.pictures_ready()) == 1
    });
    finish(&mut shelf);
    let store = DocumentStore::open(&path).unwrap();
    let used = assets_used_by(store.document());
    let used: Vec<String> = used.into_iter().map(str::to_owned).collect();
    assert_eq!(used.len(), 1);
    assert!(store.asset(&used[0]).unwrap().is_some());
    assert_eq!(
        store
            .document()
            .blocks()
            .filter_map(|node| BlockPicture::of(node))
            .count(),
        1
    );
    store.close().unwrap();
}

#[gpui::test]
fn the_image_in_the_text_applies_to_one_choice_of_files(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    let blocks = |shelf: &mut Shelf| shelf.view(|view, _, _| view.page().document().block_count());
    let before = blocks(&mut shelf);
    shelf.insert_from(&folder, "editor.image.insertInText");
    assert_eq!(blocks(&mut shelf), before);
    shelf.insert_from(&folder, "editor.image.insert");
    assert!(blocks(&mut shelf) > before);
}

#[gpui::test]
fn an_image_is_described_in_a_field_beside_it(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.insert_from(&folder, "editor.image.insert");
    let block = shelf.view(|view, _, _| {
        let blocks = view.page().document().blocks();
        blocks
            .map(|node| BlockPicture::of(node))
            .position(|found| found.is_some())
    });
    shelf.put_caret_on(block.unwrap());
    shelf.command("editor.image.describe");
    shelf.cx.run_until_parked();
    assert!(shelf.has(FIELD));
    shelf.cx.simulate_input("  Mill ");
    shelf.strike("enter");
    assert!(!shelf.has(FIELD));
    assert_eq!(shelf.description().as_deref(), Some("Mill"));
    shelf.command("editor.image.describe");
    shelf.cx.run_until_parked();
    shelf.cx.simulate_input("River");
    shelf.strike("escape");
    assert_eq!(shelf.description().as_deref(), Some("Mill"));
}

fn size(shelf: &mut Shelf) -> f64 {
    shelf.view(|view, _, _| view.picture_values().unwrap().percent)
}

fn type_into(shelf: &mut Shelf, field: &'static str, text: &str) {
    shelf.point_and_click(field);
    shelf.strike("ctrl-a");
    shelf.cx.simulate_input(text);
}

#[gpui::test]
fn the_image_tab_shows_and_changes_the_image_at_the_caret(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_large_window(&folder, cx);
    shelf.strike("ctrl-alt-shift-l");
    assert!(!shelf.has("tool-settingsImage"));
    shelf.insert_from(&folder, "editor.image.insert");
    let block = shelf.view(|view, _, _| {
        let mut blocks = view.page().document().blocks();
        blocks.position(|node| BlockPicture::of(node).is_some())
    });
    shelf.put_caret_on(block.unwrap());
    assert_eq!(shelf.tab(), "Image");

    type_into(&mut shelf, "image-field-Width", "40");
    shelf.strike("enter");
    assert_eq!(size(&mut shelf), 40.0);
    shelf.point_and_click("image-Increase: Width");
    assert_eq!(size(&mut shelf), 50.0);
    shelf.point_and_click("action-editor.image.full");
    assert_eq!(size(&mut shelf), 100.0);
    shelf.point_and_click("image-editor.align.end");
    let align = EditorCommand::called("editor.align.end").unwrap();
    assert!(shelf.view(|view, _, _| view.page().is_on(align)));

    type_into(&mut shelf, "field-Description", "Mill");
    shelf.point_and_click("image-field-Width");
    assert_eq!(shelf.description().as_deref(), Some("Mill"));

    shelf.point_and_click("action-editor.image.move");
    assert_eq!(shelf.tab(), "Image");
    type_into(&mut shelf, "image-field-Height", "300");
    shelf.strike("enter");
    assert_eq!(size(&mut shelf), 300.0);
    assert_eq!(shelf.description().as_deref(), Some("Mill"));
    let centered = EditorCommand::called("editor.image.centered").unwrap();
    let EditorCommand::Image(centered) = centered else {
        panic!("{centered:?}");
    };
    shelf.point_and_click("switch-Centre on text");
    assert!(shelf.view(|view, _, _| view.page().is_on_on_image(centered)));
    finish(&mut shelf);
}

#[gpui::test]
fn the_caption_of_an_image_is_written_at_once(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_large_window(&folder, cx);
    shelf.insert_from(&folder, "editor.image.insert");
    let block = shelf.view(|view, _, _| {
        let mut blocks = view.page().document().blocks();
        blocks.position(|node| BlockPicture::of(node).is_some())
    });
    shelf.put_caret_on(block.unwrap());
    shelf.command("editor.image.properties");
    assert_eq!(shelf.tab(), "Image");
    shelf.point_and_click("action-editor.image.caption");
    assert!(!shelf.has("tool-settingsImage"));
    shelf.cx.simulate_input("The mill");
    assert!(shelf.written().contains("The mill"));
    finish(&mut shelf);
}
