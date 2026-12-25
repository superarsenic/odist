use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::TestAppContext;
use scribe_core::StyleRef;
use scribe_core::style::ParagraphLook;
use scribe_store::{PROJECT_FILE_NAME, ProjectFile, SettingsKind};

const UPDATE: &str = "ctrl-alt-u";

impl Shelf {
    fn style(&mut self, style: StyleRef) -> ParagraphLook {
        self.cx.run_until_parked();
        self.cx.read(|cx| {
            let project = self.project.read(cx);
            project.resolved_styles().paragraph(style).clone()
        })
    }
}

fn style_settings(folder: &TestFolder) -> Vec<String> {
    let path = folder.book().join(PROJECT_FILE_NAME);
    let elsewhere = folder.0.join("another computer");
    let file = ProjectFile::open(&path, &elsewhere, SettingsKind::Project).unwrap();
    let settings = file.settings();
    let keys = settings.keys().filter(|key| key.contains("tyle"));
    keys.cloned().collect()
}

#[gpui::test]
fn a_style_updated_to_match_the_text_is_kept_in_the_project(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    let usual = shelf.style(StyleRef::Body);
    shelf.strike("ctrl-a ctrl-i");
    shelf.strike(UPDATE);
    assert!(shelf.style(StyleRef::Body).italic);
    let has_own_marks = shelf.cx.read(|cx| {
        let chapter = shelf.project.read(cx).current().unwrap().read(cx);
        !chapter.view().read(cx).page().look().is_empty()
    });
    assert!(!has_own_marks);
    finish(&mut shelf);
    assert_eq!(style_settings(&folder), ["paragraphStyle/Body"]);

    let mut again = Shelf::in_main_window(&folder, cx);
    again.open_book(&folder);
    assert!(again.style(StyleRef::Body).italic);
    again.act(|project, _, cx| {
        project.change_styles(
            |styles| {
                let usual = Default::default();
                styles.paragraphs.set_changes(StyleRef::Body, usual);
            },
            cx,
        );
    });
    assert_eq!(again.style(StyleRef::Body), usual);
    finish(&mut again);
    assert!(style_settings(&folder).is_empty());
}

#[gpui::test]
fn a_changed_style_is_reset_from_the_palette_of_commands(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    let usual = shelf.style(StyleRef::Body);
    let reset = |shelf: &mut Shelf| {
        shelf.strike("ctrl-shift-p");
        shelf.cx.simulate_input("Reset the style to its defaults");
        shelf.strike("enter escape");
    };
    shelf.strike("ctrl-a ctrl-b");
    shelf.strike(UPDATE);
    assert!(shelf.style(StyleRef::Body).bold);
    reset(&mut shelf);
    assert_eq!(shelf.style(StyleRef::Body), usual);
    finish(&mut shelf);
}
