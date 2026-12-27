use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::{Modifiers, TestAppContext, point, px};
use odist_core::{Node, NodeKind, StyleRef, Text};

fn heading(text: &str) -> Node {
    Node::paragraph(Text::plain(text)).styled(StyleRef::Heading(1))
}

fn with_contents(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    let mut shelf = in_a_chapter(folder, cx);
    shelf.command("editor.contents.insert");
    shelf.strike("ctrl-end enter");
    shelf.cx.simulate_input("Later");
    shelf.command("editor.style.apply.heading1");
    shelf
}

fn put_caret_on_contents(shelf: &mut Shelf) {
    shelf.view(|view, window, cx| {
        view.with_page(window, cx, |page| {
            let blocks = page.document().blocks();
            let mut contents = blocks.filter(|node| node.kind == NodeKind::Contents);
            let id = contents.next().unwrap().id;
            page.select(odist_core::Selection::at(odist_core::Position::new(id, 0)));
        });
    });
}

fn is_in_heading(shelf: &mut Shelf) -> bool {
    shelf.view(|view, _, _| {
        let page = view.page();
        let node = page.document().node(page.selection().caret.node).unwrap();
        node.text().is_some_and(|text| text.as_str() == "Later")
    })
}

#[gpui::test]
fn an_entry_leads_to_its_heading_with_control_and_a_click(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_contents(&folder, cx);
    put_caret_on_contents(&mut shelf);
    assert!(!is_in_heading(&mut shelf));
    let place = shelf.view(|view, _, cx| {
        let id = view.page().selection().caret.node;
        let line = view.step(cx, |page| page.layout_mut().line_area(id, 0));
        view.in_window(line.unwrap().area).origin + point(px(6.0), px(8.0))
    });
    shelf.cx.simulate_click(place, Modifiers::control());
    shelf.cx.run_until_parked();
    assert!(is_in_heading(&mut shelf));
    finish(&mut shelf);
}

#[gpui::test]
fn alt_enter_on_the_contents_offers_the_headings(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_contents(&folder, cx);
    put_caret_on_contents(&mut shelf);
    shelf.strike("alt-enter");
    assert!(shelf.has("palette"));
    shelf.cx.simulate_input("Later");
    shelf.strike("enter");
    assert!(is_in_heading(&mut shelf));
    finish(&mut shelf);
}

fn shown_contents(shelf: &mut Shelf) -> String {
    shelf.view(|view, _, cx| {
        view.step(cx, |page| {
            let mut blocks = page.document().blocks();
            let id = blocks
                .find(|node| node.kind == NodeKind::Contents)
                .unwrap()
                .id;
            let written = page.layout_mut().paragraph(id).unwrap();
            written.layout().shown_text().to_owned()
        })
    })
}

#[gpui::test]
fn a_contents_chapter_lists_the_whole_project(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write_nodes("Zone", vec![heading("Far away")]);
    let mut shelf = with_contents(&folder, cx);
    shelf.command("workspace.newContents");
    shelf.wait_for("the list has both chapters", |shelf| {
        let is_open = shelf.view(|view, _, _| {
            let mut blocks = view.page().document().blocks();
            blocks.any(|node| node.lists_project())
        });
        is_open && {
            let shown = shown_contents(shelf);
            shown == "One\nLater\nZone\nFar away"
        }
    });
    put_caret_on_contents(&mut shelf);
    shelf.strike("alt-enter");
    assert!(shelf.has("palette"));
    shelf.cx.simulate_input("far");
    assert!(shelf.has("entry-0"));
    shelf.strike("enter");
    shelf.wait_for("the heading of the closed chapter is reached", |shelf| {
        shelf.text() == "Far away"
    });
    finish(&mut shelf);
}

#[gpui::test]
fn the_tab_appears_on_the_contents_and_changes_them(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_contents(&folder, cx);
    shelf.command("view.pageSetup.toggle");
    assert!(!shelf.has("tool-settingsContents"));
    put_caret_on_contents(&mut shelf);
    assert!(shelf.has("tool-settingsContents"));
    let values =
        |shelf: &mut Shelf| shelf.view(|view, _, _| view.page().contents_values().unwrap());
    shelf.command("editor.contents.fewerLevels");
    assert_eq!(values(&mut shelf).levels, 2);
    shelf.command("editor.contents.properties");
    assert!(!shelf.has("tool-settingsContents"));
    shelf.command("editor.contents.properties");
    shelf.point_and_click("switch-Whole project");
    assert!(values(&mut shelf).of_project);
    assert!(shown_contents(&mut shelf).contains("One"));
    shelf.point_and_click("switch-Chapter titles");
    assert!(!values(&mut shelf).chapter_titles);
    assert!(!shown_contents(&mut shelf).contains("One"));
    finish(&mut shelf);
}
