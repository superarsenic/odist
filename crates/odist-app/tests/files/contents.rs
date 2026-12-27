use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::{Modifiers, TestAppContext, point, px};
use odist_core::NodeKind;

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
