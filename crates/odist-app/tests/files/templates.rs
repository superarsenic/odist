use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::TestAppContext;
use odist_core::style::Styles;
use odist_core::{Id, PageSetup, StyleRef};
use odist_workspace::ProjectTemplate;

const SAVE: &str = "workspace.saveTemplate";
const APPLY: &str = "workspace.applyTemplate";

impl Shelf {
    fn look(&mut self) -> (Styles, PageSetup) {
        self.cx.read(|cx| {
            let project = self.project.read(cx);
            (project.styles().clone(), project.page_setup().clone())
        })
    }

    fn add_own_style(&mut self, name: &str) -> StyleRef {
        let style = StyleRef::Custom(Id::generate());
        self.act(|project, _, cx| {
            project.change_styles(
                |styles| {
                    styles.paragraphs.add(style, name, Some(StyleRef::Body));
                },
                cx,
            );
        });
        style
    }
}

#[gpui::test]
fn a_template_gives_another_project_the_same_look_and_leaves_its_text(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    let letter = shelf.add_own_style("Letter");
    shelf.act(|project, _, cx| project.change_page_setup(|setup| setup.columns = 2, cx));
    let file = folder.0.join("look.odist-template");
    shelf.will_choose(file.clone());
    shelf.command(SAVE);
    shelf.wait_for("the template", |_| file.is_file());
    let (styles, setup) = shelf.look();
    finish(&mut shelf);

    let other = TestFolder::new();
    let mut elsewhere = in_a_chapter(&other, cx);
    let note = elsewhere.add_own_style("Note to self");
    let before = elsewhere.look();
    let text = elsewhere.on_page(|page| page.document().clone());
    elsewhere.will_choose(file);
    elsewhere.command(APPLY);
    elsewhere.wait_for("the look", |shelf| shelf.look().1 == setup);
    let (worn, _) = elsewhere.look();
    assert_eq!(worn.paragraphs.name(letter), styles.paragraphs.name(letter));
    assert!(worn.paragraphs.look(note).is_some());
    assert!(elsewhere.on_page(|page| *page.document() == text));

    let message = elsewhere.messages().pop().unwrap();
    assert!(message.starts_with("Template applied."), "{message}");
    let kept = message.rsplit(" is in ").next().unwrap();
    let kept = ProjectTemplate::read(kept.trim_end_matches('.').as_ref()).unwrap();
    assert_eq!((kept.styles, kept.setup), before);
    elsewhere.wait_until_saved();
    finish(&mut elsewhere);

    let mut again = Shelf::in_main_window(&other, cx);
    again.open_book(&other);
    assert_eq!(again.look(), (worn, setup));
    finish(&mut again);
}

#[gpui::test]
fn a_file_that_is_no_template_changes_nothing(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    let before = shelf.look();
    let file = folder.beside("notes.txt", "text");
    shelf.will_choose(file);
    shelf.command(APPLY);
    shelf.wait_for("the reason", |shelf| shelf.has("OK"));
    shelf.point_and_click("OK");
    assert_eq!(shelf.look(), before);
    finish(&mut shelf);
}
