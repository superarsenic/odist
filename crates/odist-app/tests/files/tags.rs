use crate::menus::finish;
use crate::project_search::write_chapter;
use crate::shelf::{Shelf, TestFolder, text_in};
use gpui::{TestAppContext, px, size};
use odist_core::given_tags;
use odist_workspace::{FileExport, Format, ProjectPath, Switch};
use std::time::Duration;

const BETWEEN_COUNTS: Duration = Duration::from_millis(250);
const FIRST: &str = "tag-row-1";

fn with_tags(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    write_chapter(
        folder,
        "Arrival",
        &["The harbour #plot", "No ship.", "#Calm sea"],
    );
    write_chapter(folder, "Departure", &["Morning #plot #war", "Evening #war"]);
    let mut shelf = Shelf::in_main_window(folder, cx);
    shelf.open_book(folder);
    shelf.open("Arrival");
    shelf.cx.simulate_resize(size(px(1400.0), px(900.0)));
    shelf.command("app.extensions.tags");
    assert!(shelf.is_turned_on(Switch::TagsExtension));
    shelf
}

fn wait_for_tags(shelf: &mut Shelf, wanted: &[&str]) {
    let wanted: Vec<String> = wanted.iter().map(ToString::to_string).collect();
    shelf.wait_for("the tags are listed", |shelf| {
        shelf.cx.executor().advance_clock(BETWEEN_COUNTS);
        listed(shelf) == wanted
    });
}

fn listed(shelf: &mut Shelf) -> Vec<String> {
    shelf.cx.run_until_parked();
    shelf.cx.read(|cx| {
        let known = cx.try_global::<odist_app::editor::KnownTags>();
        let known = known.map(|known| known.0.clone()).unwrap_or_default();
        let known = known.iter();
        known
            .map(|tag| format!("{} {}", tag.name, tag.count))
            .collect()
    })
}

fn chapter_and_place(shelf: &mut Shelf) -> (Vec<String>, Vec<String>) {
    let owned = |names: Vec<&str>| names.into_iter().map(ToOwned::to_owned).collect();
    let caret = shelf.selection().caret.node;
    shelf.view(|view, _, _| {
        let document = view.page().document();
        let place = given_tags(&document.node(caret).unwrap().attributes);
        (owned(given_tags(document.details())), owned(place))
    })
}

#[gpui::test]
fn the_tags_of_all_chapters_are_listed_and_found(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_tags(&folder, cx);
    wait_for_tags(&mut shelf, &["Calm 1", "plot 2", "war 2"]);
    shelf.command("editor.tag.list");
    assert!(shelf.has(FIRST) && shelf.has("tag-row-3") && !shelf.has("tag-row-4"));
    shelf.point_and_click("tag-row-3");
    shelf.wait_for("the places are listed", |shelf| {
        shelf.has("found-2 in 1 chapter")
    });
    shelf.strike("ctrl-a");
    shelf.cx.simulate_input("#war #PLOT");
    shelf.wait_for("the place with both is found", |shelf| {
        shelf.has("found-1 in 1 chapter")
    });
    shelf.strike("enter");
    shelf.wait_for_title(Some("Departure"));
    shelf.command("app.extensions.tags");
    assert!(!shelf.has(FIRST));
    finish(&mut shelf);
}

#[gpui::test]
fn tags_are_given_to_the_chapter_and_the_paragraph(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_tags(&folder, cx);
    shelf.command("editor.tag.list");
    shelf.point_and_click("tags-of-chapter");
    shelf.cx.simulate_input("draft, #Part-1");
    shelf.strike("enter");
    shelf.point_and_click("tags-of-place");
    shelf.cx.simulate_input("sea");
    shelf.strike("enter");
    let names = |names: &[&str]| names.iter().map(ToString::to_string).collect::<Vec<_>>();
    let given = (names(&["draft", "Part-1"]), names(&["sea"]));
    assert_eq!(chapter_and_place(&mut shelf), given);
    shelf.cx.simulate_input(" 2nd");
    shelf.strike("enter");
    assert_eq!(chapter_and_place(&mut shelf), given);
    wait_for_tags(
        &mut shelf,
        &["Calm 1", "draft 1", "Part-1 1", "plot 2", "sea 1", "war 2"],
    );
    finish(&mut shelf);
}

#[gpui::test]
fn a_tag_is_renamed_in_open_and_closed_chapters(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_tags(&folder, cx);
    wait_for_tags(&mut shelf, &["Calm 1", "plot 2", "war 2"]);
    shelf.command("editor.tag.list");
    shelf.point_and_click("rename-tag-2");
    assert!(shelf.has("tag-name"));
    shelf.cx.simulate_input("two words");
    shelf.strike("enter");
    assert!(shelf.has("tag-name"));
    shelf.strike("ctrl-a");
    shelf.cx.simulate_input("story");
    shelf.strike("enter");
    assert!(!shelf.has("tag-name"));
    wait_for_tags(&mut shelf, &["Calm 1", "story 2", "war 2"]);
    assert!(shelf.text().contains("The harbour #story"));
    assert!(text_in(&folder.chapter("Departure")).contains("Morning #story #war"));
    shelf.command("editor.undo");
    assert!(shelf.text().contains("The harbour #plot"));
    shelf.open("Departure");
    assert!(shelf.text().contains("Morning #story #war"));
    finish(&mut shelf);
}

#[gpui::test]
fn known_tags_are_offered_while_one_is_typed(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_tags(&folder, cx);
    wait_for_tags(&mut shelf, &["Calm 1", "plot 2", "war 2"]);
    shelf.strike("end");
    shelf.cx.simulate_input(" and #");
    assert!(shelf.has("offered-tag-3"));
    shelf.cx.simulate_input("w");
    assert!(shelf.has("offered-tag-1") && !shelf.has("offered-tag-2"));
    shelf.strike("tab");
    assert!(!shelf.has("offered-tags"));
    shelf.cx.simulate_input("#");
    shelf.strike("down down enter");
    assert!(shelf.text().contains("and #war #war "));
    shelf.cx.simulate_input("#ca");
    assert!(shelf.has("offered-tags"));
    shelf.strike("escape");
    assert!(!shelf.has("offered-tags"));
    shelf.cx.simulate_input("l");
    shelf.strike("enter");
    shelf.cx.simulate_input("new");
    assert!(shelf.text().contains("#cal\nnew"));
    shelf.cx.simulate_input(" #p");
    shelf.point_and_click("offered-tag-1");
    assert!(shelf.text().contains("new #plot "));
    shelf.cx.simulate_input("#p");
    assert!(shelf.has("offered-tags"));
    shelf.command("editor.tag.list");
    assert!(shelf.has(FIRST) && !shelf.has("offered-tags"));
    finish(&mut shelf);
}

#[gpui::test]
fn tags_are_left_out_of_exports_unless_they_are_wanted(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_tags(&folder, cx);
    let exported = |shelf: &mut Shelf, with_tags| {
        let chapter = ProjectPath::new("Arrival.odist").unwrap();
        let file = folder.book().join("out.txt");
        let export = FileExport {
            chapter,
            format: Format::Text,
            file: file.clone(),
            image_folder: None,
            may_replace: true,
        };
        let project = shelf.project.clone();
        let writing = shelf.cx.update(|_, cx| {
            project.update(cx, |project, cx| {
                project.export_files(vec![export], "out".into(), with_tags, cx)
            })
        });
        shelf.finish_task(writing).unwrap();
        std::fs::read_to_string(file).unwrap()
    };
    let without = exported(&mut shelf, false);
    assert!(without.contains("The harbour") && without.contains("sea"));
    assert!(!without.contains('#'));
    assert!(exported(&mut shelf, true).contains("The harbour #plot"));
    shelf.command("app.extensions.tags");
    assert!(exported(&mut shelf, false).contains("The harbour #plot"));
    finish(&mut shelf);
}

#[gpui::test]
fn nothing_is_offered_while_the_extension_is_off(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_tags(&folder, cx);
    wait_for_tags(&mut shelf, &["Calm 1", "plot 2", "war 2"]);
    shelf.command("app.extensions.tags");
    shelf.strike("end");
    shelf.cx.simulate_input(" #w");
    assert!(!shelf.has("offered-tags"));
    finish(&mut shelf);
}
