use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::{Entity, Modifiers, TestAppContext, px, size};
use gpui_component::Root;
use odist_app::window::MainWindow;
use odist_core::{
    CharOffset, Document, DocumentParts, Id, Node, Position, Selection, StyleRef, Text,
};
use odist_store::DocumentStore;
use odist_workspace::{ProjectPath, ProjectPlace};
use std::sync::Arc;
use std::time::Duration;

struct Harbour {
    document: Id,
    heading: Id,
}

fn write_harbour(folder: &TestFolder, name: &str) -> Harbour {
    let heading = Node::paragraph(Text::plain("Harbour")).styled(StyleRef::Heading(1));
    let nodes = vec![Node::paragraph(Text::plain("before")), heading.clone()];
    let document = Id::generate();
    let parts = DocumentParts::in_order(document, nodes);
    let contents = Document::from_parts(parts).unwrap();
    let store = DocumentStore::create(&folder.chapter(name), &contents, &[]).unwrap();
    store.close().unwrap();
    Harbour {
        document,
        heading: heading.id,
    }
}

impl Shelf {
    pub fn main_window(&mut self) -> Entity<MainWindow> {
        self.cx.update(|window, cx| {
            let root = window.root::<Root>().flatten().unwrap();
            let view = root.read(cx).view().clone();
            view.downcast::<MainWindow>().unwrap()
        })
    }

    fn choose_link(&mut self, from: u32, to: u32, typed: &str) {
        self.select_text(from, to);
        self.strike("ctrl-k");
        assert!(self.has("palette"));
        self.cx.simulate_input(typed);
        self.wait_for("something is offered", |shelf| shelf.has("entry-0"));
        self.strike("enter");
        assert!(!self.has("palette"));
    }

    fn address(&mut self, offset: u32) -> Option<Arc<str>> {
        self.view(|view, _, _| {
            let text = view.page().document().block_at(0)?.text()?.clone();
            text.marks_at(CharOffset(offset))?.link.clone()
        })
    }

    fn first_text(&mut self) -> String {
        self.view(|view, _, _| {
            let block = view.page().document().block_at(0).unwrap().clone();
            block.text().unwrap().as_str().to_owned()
        })
    }

    fn described(&mut self, address: &str) -> String {
        let main = self.main_window();
        let address = address.into();
        let describing = self
            .cx
            .read(|cx| main.read(cx).description_of_link(&address, cx));
        self.finish_task(describing)
    }

    fn open_address(&mut self, address: &str) {
        self.view(|view, window, cx| {
            view.with_page(window, cx, |page| {
                let id = page.document().block_at(0).unwrap().id;
                page.select(Selection {
                    anchor: Position::new(id, 0),
                    caret: Position::new(id, 1),
                });
                page.link_to(address, "").unwrap();
            });
        });
        self.strike("alt-enter");
    }

    fn wait_for_message(&mut self, text: &str) {
        self.wait_for(text, |shelf| {
            shelf.messages().iter().any(|message| message == text)
        });
    }
}

#[gpui::test]
fn text_is_linked_to_addresses_and_headings_of_closed_chapters(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let harbour = write_harbour(&folder, "Port");
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.open("One");
    shelf.write("Sail to the harbour or read more. ");
    shelf.choose_link(8, 19, "harb");
    let place = ProjectPlace {
        document: harbour.document,
        paragraph: Some(harbour.heading),
    };
    let address = shelf.address(8).unwrap();
    assert_eq!(*address, place.to_string());
    shelf.choose_link(23, 32, "example.org/more");
    assert_eq!(
        shelf.address(23).as_deref(),
        Some("https://example.org/more")
    );
    assert!(
        shelf
            .first_text()
            .starts_with("Sail to the harbour or read more.")
    );
    shelf.select_text(25, 25);
    shelf.strike("alt-enter");
    assert_eq!(
        shelf.cx.opened_url().as_deref(),
        Some("https://example.org/more")
    );
    assert_eq!(shelf.described(&address), "Port › Harbour");
    shelf.select_text(10, 10);
    shelf.strike("alt-enter");
    shelf.wait_for_title(Some("Port"));
    let selection = shelf.view(|view, _, _| view.page().selection());
    assert_eq!(selection, Selection::at(Position::new(harbour.heading, 0)));
}

#[gpui::test]
fn links_are_inserted_changed_and_removed(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.open("One");
    shelf.choose_link(0, 0, "example.org");
    assert_eq!(shelf.first_text(), "example.orgtext");
    assert_eq!(shelf.address(10).as_deref(), Some("https://example.org"));
    assert_eq!(shelf.address(11), None);
    shelf.choose_link(3, 3, "example.com");
    for offset in [0, 10] {
        assert_eq!(
            shelf.address(offset).as_deref(),
            Some("https://example.com")
        );
    }
    shelf.select_text(3, 3);
    shelf.strike("ctrl-k");
    shelf.cx.simulate_input("example.org");
    shelf.strike("escape");
    assert_eq!(shelf.address(0).as_deref(), Some("https://example.com"));
    shelf.strike("ctrl-k");
    shelf.strike("down enter");
    assert_eq!(shelf.address(0), None);
}

#[gpui::test]
fn places_that_are_gone_and_other_addresses_are_refused(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let harbour = write_harbour(&folder, "Port");
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.open("One");
    let gone = ProjectPlace {
        document: Id::generate(),
        paragraph: None,
    };
    shelf.open_address(&gone.to_string());
    shelf.wait_for_message("The chapter is no longer in the project.");
    let description = shelf.described(&gone.to_string());
    assert_eq!(description, "This chapter is no longer in the project");
    shelf.open_address("file:///C:/Windows/notepad.exe");
    assert_eq!(shelf.cx.opened_url(), None);
    let without_heading = ProjectPlace {
        document: harbour.document,
        paragraph: Some(Id::generate()),
    };
    shelf.open_address(&without_heading.to_string());
    shelf.wait_for_message("The place is no longer in “Port”.");
}

#[gpui::test]
fn a_tip_says_where_a_link_leads(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.open("One");
    shelf.choose_link(0, 4, "example.org");
    let place = shelf.view(|view, _, cx| {
        let id = view.page().document().block_at(0).unwrap().id;
        let line = view.step(cx, |page| page.layout_mut().line_area(id, 0));
        let line = line.unwrap().area;
        view.in_window(line).origin + gpui::point(gpui::px(6.0), gpui::px(8.0))
    });
    shelf.cx.simulate_mouse_move(place, None, Modifiers::none());
    assert!(!shelf.has("text-tip"));
    shelf
        .cx
        .executor()
        .advance_clock(Duration::from_millis(600));
    shelf.cx.run_until_parked();
    assert!(shelf.has("text-tip"));
    let main = shelf.main_window();
    let text = shelf.cx.read(|cx| main.read(cx).shown_text_tip().cloned());
    assert_eq!(text.as_deref(), Some("https://example.org"));
    shelf.strike("right");
    assert!(!shelf.has("text-tip"));
}

#[gpui::test]
fn the_places_that_link_to_the_open_chapter_are_listed(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    write_harbour(&folder, "Port");
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.cx.simulate_resize(size(px(1300.0), px(900.0)));
    shelf.open("One");
    shelf.write("Sail to the harbour or to the port. ");
    shelf.choose_link(8, 19, "harb");
    shelf.choose_link(30, 34, "port");
    shelf.command("view.links.toggle");
    shelf.wait_for("no chapter links here", |shelf| shelf.has("no-links-here"));
    shelf.wait_until_saved();
    shelf.strike("ctrl-w");
    shelf.open("Port");
    shelf.wait_for("the links are listed", |shelf| shelf.has("link-here-1"));
    assert!(!shelf.has("link-here-2") && !shelf.has("no-links-here"));
    assert!(shelf.has("link-from-One → Harbour") && shelf.has("link-from-One"));
    shelf.command("view.links.focus");
    shelf.strike("down enter");
    shelf.wait_for_title(Some("One"));
    let selection = shelf.selection();
    assert_eq!(selection.anchor.offset, CharOffset(30));
    assert_eq!(selection.caret.offset, CharOffset(34));
    shelf.wait_for("the other chapter has none", |shelf| {
        shelf.has("no-links-here")
    });

    shelf.strike("backspace");
    shelf.open("Port");
    shelf.wait_for("the removed link is gone", |shelf| {
        let pause = Duration::from_millis(200);
        shelf.cx.executor().advance_clock(pause);
        shelf.has("link-here-0") && !shelf.has("link-here-1")
    });
    shelf.point_and_click("link-here-0");
    shelf.wait_for_title(Some("One"));
    assert_eq!(shelf.selection().anchor.offset, CharOffset(8));
    shelf.point_and_click("tool-sideLinks");
    assert!(!shelf.has("sidebar"));
}

#[gpui::test]
fn the_sidebar_changes_between_chapters_and_links(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.strike("f9");
    shelf.command("view.outline.toggle");
    assert!(shelf.has("chapters") && shelf.has("outline") && !shelf.has("links-here"));
    shelf.point_and_click("tool-sideLinks");
    assert!(shelf.has("links-here") && !shelf.has("chapters") && !shelf.has("outline"));
    shelf.point_and_click("tool-sideChapters");
    assert!(shelf.has("chapters") && shelf.has("outline") && !shelf.has("links-here"));
    shelf.command("view.links.toggle");
    assert!(shelf.has("links-here"));
    shelf.strike("f9");
    assert!(shelf.has("chapters") && !shelf.has("links-here"));
    shelf.command("view.links.toggle");
    shelf.command("view.links.toggle");
    assert!(shelf.has("chapters") && shelf.has("outline"));
    shelf.point_and_click("tool-sideChapters");
    assert!(!shelf.has("sidebar"));
    shelf.command("view.links.toggle");
    shelf.strike("f11");
    assert!(!shelf.has("sidebar"));
    shelf.strike("f11");
    assert!(shelf.has("links-here"));
    shelf.point_and_click("tool-sideLinks");
    assert!(!shelf.has("sidebar"));
    shelf.cx.simulate_input("x");
    assert!(shelf.written().contains('x'));
    finish(&mut shelf);
}

#[gpui::test]
fn a_chapter_that_is_still_closing_can_be_opened_again(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    write_harbour(&folder, "Port");
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.open("Port");
    shelf.open("One");
    shelf.write("new ");
    let place = |name| ProjectPath::new(name).unwrap();
    let one = place("One.odist");
    shelf.act(|project, window, cx| {
        project.close_current(window, cx);
        project.open_chapter(&one, window, cx);
    });
    let is_open_again = |shelf: &mut Shelf| {
        let current = shelf
            .cx
            .read(|cx| shelf.project.read(cx).current().cloned());
        current.is_some_and(|chapter| {
            shelf.cx.read(|cx| {
                let chapter = chapter.read(cx);
                !chapter.is_closing() && chapter.path().ends_with("One.odist")
            })
        })
    };
    shelf.wait_for("it is open again", is_open_again);
    assert_eq!(shelf.written(), "new text");
    let port = place("Port.odist");
    shelf.act(|project, window, cx| {
        project.close_current(window, cx);
        project.open_chapter(&one, window, cx);
        project.open_chapter(&port, window, cx);
    });
    shelf.wait_for_title(Some("Port"));
    shelf.wait_for("the other is closed", |shelf| {
        shelf.cx.read(|cx| {
            let project = shelf.project.read(cx);
            project.chapter_at(&folder.chapter("One"), cx).is_none()
        })
    });
    assert_eq!(shelf.title().as_deref(), Some("Port"));
}
