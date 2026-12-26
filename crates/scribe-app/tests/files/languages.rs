use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::{TestAppContext, px, size};
use scribe_app::platform::{Language, use_language};
use scribe_core::CharacterStyleRef;

const BUTTON: &str = "workspace.language";

struct Danish;

impl Language for Danish {
    fn preferred(&self) -> Option<String> {
        Some("da-DK".into())
    }
}

struct Unnamed;

impl Language for Unnamed {
    fn preferred(&self) -> Option<String> {
        Some("C".into())
    }
}

impl Shelf {
    fn language(&mut self) -> String {
        self.cx.read(|cx| self.project.read(cx).language(cx))
    }
}

#[gpui::test]
fn the_language_of_a_project_is_chosen_in_the_status_bar_and_kept(cx: &mut TestAppContext) {
    cx.update(|cx| use_language(Danish, cx));
    let (folder, other) = (TestFolder::new(), TestFolder::new());
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.cx.simulate_resize(size(px(1200.0), px(800.0)));
    assert!(shelf.has("language-Danish (Denmark)"));
    shelf.point_and_click(BUTTON);
    assert!(shelf.has("palette"));
    shelf.cx.simulate_input("kingdom english");
    shelf.strike("enter");
    assert!(!shelf.has("palette"));
    assert_eq!(shelf.language(), "en-GB");
    assert!(shelf.has("language-English (United Kingdom)"));
    assert!(shelf.is_text_focused());
    shelf.strike("ctrl-alt-s escape");
    assert_eq!(shelf.language(), "en-GB");
    finish(&mut shelf);

    let mut elsewhere = in_a_chapter(&other, cx);
    assert_eq!(elsewhere.language(), "da-DK");
    finish(&mut elsewhere);

    let mut again = Shelf::in_main_window(&folder, cx);
    again.open_book(&folder);
    assert_eq!(again.language(), "en-GB");
    finish(&mut again);
}

#[gpui::test]
fn a_changed_style_leaves_the_language_alone(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.act(|project, _, cx| project.choose_language("fi", cx));
    shelf.act(|project, _, cx| {
        let before = project.styles().clone();
        project.change_styles(
            |styles| {
                styles.characters.remove(CharacterStyleRef::Strong);
            },
            cx,
        );
        assert_ne!(*project.styles(), before);
        project.change_page_setup(|setup| setup.pageless = !setup.pageless, cx);
    });
    assert_eq!(shelf.language(), "fi");
    finish(&mut shelf);
}

#[gpui::test]
fn the_list_starts_at_the_current_language(cx: &mut TestAppContext) {
    cx.update(|cx| use_language(Danish, cx));
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.cx.simulate_resize(size(px(1200.0), px(800.0)));
    shelf.point_and_click(BUTTON);
    shelf.strike("down enter");
    assert_eq!(shelf.language(), "da-GL");
    shelf.cx.simulate_resize(size(px(800.0), px(800.0)));
    assert!(!shelf.has(BUTTON));
    finish(&mut shelf);
}

#[gpui::test]
fn a_system_without_a_language_writes_english(cx: &mut TestAppContext) {
    cx.update(|cx| use_language(Unnamed, cx));
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    assert_eq!(shelf.language(), "en");
    finish(&mut shelf);
}
