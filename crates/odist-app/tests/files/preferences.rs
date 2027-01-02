use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::{ScrollDelta, ScrollEvent, TestAppContext, point, px, size};
use odist_app::editor::{Aids, Cursor};
use odist_app::theme::{PALETTES, Theme};
use odist_core::edit::ChapterDetails;
use odist_layout::CaretShape;
use odist_workspace::{LightOrDark, Switch};

const VIM_BUTTON: &str = "tool-editor.vim.toggle";
const OPEN: &str = "ctrl-alt-,";
const DIALOG: &str = "preferences-dialog";

impl Shelf {
    fn light_or_dark(&mut self) -> LightOrDark {
        self.cx
            .read(|cx| self.project.read(cx).settings().unwrap().light_or_dark())
    }

    fn author_in_settings(&mut self) -> String {
        self.cx.read(|cx| self.project.read(cx).author_name())
    }
}

impl Shelf {
    fn scroll_over(&mut self, name: &'static str, by: f32) {
        let position = self.area(name).unwrap().center();
        self.cx.simulate_event(ScrollEvent {
            position,
            delta: ScrollDelta::Pixels(point(px(0.0), px(by))),
            ..ScrollEvent::default()
        });
        self.cx.run_until_parked();
    }
}

fn with_preferences(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    let mut shelf = in_a_chapter(folder, cx);
    shelf.cx.simulate_resize(size(px(1300.0), px(850.0)));
    shelf.strike(OPEN);
    assert!(shelf.has(DIALOG));
    shelf
}

#[gpui::test]
fn settings_change_at_once_by_keyboard_and_mouse(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_preferences(&folder, cx);
    shelf.strike("down");
    assert!(shelf.has("preferences-title-Editing"));
    assert!(!shelf.is_turned_on(Switch::LineNumbers));
    shelf.strike("tab right");
    assert_eq!(shelf.cx.read(Cursor::of).shape, CaretShape::Block);
    shelf.strike("tab tab tab");
    shelf.cx.simulate_keystrokes("space");
    shelf.release("space");
    assert!(!shelf.is_turned_on(Switch::CursorBlinks));
    shelf.strike("tab");
    shelf.cx.simulate_keystrokes("space");
    shelf.release("space");
    assert!(shelf.is_turned_on(Switch::LineNumbers));
    assert!(shelf.worn::<Aids>().shows_numbers);
    shelf.point_and_click("preference-Line numbers");
    let had_bars = shelf.is_turned_on(Switch::ParagraphBars);
    shelf.point_and_click("preference-Paragraph bars");
    assert_eq!(shelf.is_turned_on(Switch::ParagraphBars), had_bars);

    shelf.point_and_click("preferences-Appearance");
    shelf.point_and_click("preference-Light");
    assert_eq!(shelf.light_or_dark(), LightOrDark::Light);
    assert!(!shelf.cx.read(Theme::of).is_dark);
    shelf.strike("right");
    assert_eq!(shelf.light_or_dark(), LightOrDark::Dark);
    assert!(shelf.cx.read(Theme::of).is_dark);
    shelf.strike("left left left");
    assert_eq!(shelf.light_or_dark(), LightOrDark::System);

    assert!(shelf.has("Saved"));
    shelf.scroll_over("preference-Toolbar", -300.0);
    shelf.point_and_click("preference-Status bar");
    assert!(!shelf.is_turned_on(Switch::StatusBar));
    assert!(!shelf.has("Saved"));
    shelf.strike("escape");
    assert!(!shelf.has(DIALOG));
    assert!(shelf.is_text_focused());
    finish(&mut shelf);
}

#[gpui::test]
fn a_colour_scheme_is_chosen_from_the_previews_and_kept(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_preferences(&folder, cx);
    shelf.point_and_click("preference-Dark");
    shelf.point_and_click("scheme");
    assert!(shelf.has("schemes"));
    shelf.strike("right");
    assert_eq!(
        shelf.cx.read(Theme::of),
        Theme::new(&PALETTES[1], true, false)
    );
    let nord = PALETTES.iter().find(|known| known.id == "nord").unwrap();
    assert!(shelf.has(DIALOG));
    shelf.strike("escape");
    assert!(shelf.has(DIALOG) && !shelf.has("schemes"));
    shelf.point_and_click("scheme");
    shelf.point_and_click("preference-High contrast");
    let contrast = shelf.cx.read(Theme::of);
    shelf.strike("left left left");
    assert_ne!(shelf.cx.read(Theme::of), contrast);
    shelf.point_and_click("preference-Nord");
    shelf.point_and_click("preferences-title-Appearance");
    assert!(shelf.has(DIALOG) && !shelf.has("schemes"));
    shelf.strike("escape");
    finish(&mut shelf);
    let mut again = Shelf::in_main_window(&folder, cx);
    again.open_book(&folder);
    assert_eq!(again.cx.read(Theme::of), Theme::new(nord, true, false));
    finish(&mut again);
}

#[gpui::test]
fn vim_mode_is_an_extension_whose_button_stays_while_the_mode_is_off(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_preferences(&folder, cx);
    shelf.cx.simulate_resize(size(px(1300.0), px(850.0)));
    assert!(!shelf.has(VIM_BUTTON));
    shelf.point_and_click("preferences-Extensions");
    shelf.point_and_click("preference-Vim Mode");
    assert!(shelf.is_turned_on(Switch::Vim) && shelf.has(DIALOG));
    assert!(!shelf.has("preference-Key hints"));
    shelf.strike("escape");
    assert!(shelf.has("NORMAL") && shelf.has(VIM_BUTTON));
    shelf.point_and_click(VIM_BUTTON);
    assert!(!shelf.is_turned_on(Switch::Vim));
    assert!(!shelf.has("NORMAL") && shelf.has(VIM_BUTTON));
    shelf.point_and_click(VIM_BUTTON);
    assert!(shelf.has("NORMAL"));
    shelf.strike("space ,");
    shelf.point_and_click("preferences-Extensions");
    shelf.point_and_click("preference-Vim Mode");
    shelf.strike("escape");
    assert!(!shelf.is_turned_on(Switch::Vim) && !shelf.has(VIM_BUTTON));
    finish(&mut shelf);
}

#[gpui::test]
fn the_page_of_extensions_has_a_command_and_works_by_keyboard(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.cx.simulate_resize(size(px(1300.0), px(850.0)));
    let find = |shelf: &mut Shelf, name: &str| {
        shelf.strike("ctrl-shift-p");
        shelf.cx.simulate_input(name);
        shelf.strike("enter");
    };
    find(&mut shelf, "Vim key hints");
    let hints = shelf.is_turned_on(Switch::VimKeyHints);
    assert!(hints, "a command of an extension that is off ran");
    shelf.strike("escape escape");
    find(&mut shelf, "Extensions…");
    assert!(shelf.has("preferences-title-Extensions"));
    shelf.strike("tab");
    shelf.cx.simulate_keystrokes("space");
    shelf.release("space");
    assert!(shelf.is_turned_on(Switch::Vim));
    shelf.cx.simulate_keystrokes("space");
    shelf.release("space");
    assert!(!shelf.is_turned_on(Switch::Vim));
    shelf.strike("escape");
    find(&mut shelf, "Welcome screen");
    shelf.point_and_click("Use Vim mode");
    assert!(shelf.is_turned_on(Switch::Vim));
    shelf.point_and_click("Use Vim mode");
    assert!(!shelf.is_turned_on(Switch::Vim));
    finish(&mut shelf);
}

#[gpui::test]
fn distraction_free_mode_starts_and_ends_from_its_page(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_preferences(&folder, cx);
    shelf.point_and_click("preferences-Distraction-free");
    shelf.point_and_click("preference-Typewriter scrolling");
    shelf.point_and_click("preference-Dim other paragraphs");
    assert!(!shelf.worn::<Aids>().dims_others);
    shelf.point_and_click("Start distraction-free mode");
    assert!(!shelf.has(DIALOG) && !shelf.has("commands"));
    let aids = shelf.worn::<Aids>();
    assert!(aids.dims_others && aids.keeps_line_in_middle);
    assert!(shelf.is_text_focused());
    shelf.strike(OPEN);
    shelf.point_and_click("preferences-Distraction-free");
    shelf.point_and_click("Leave distraction-free mode");
    assert!(shelf.has("commands"));
    finish(&mut shelf);
}

#[gpui::test]
fn the_author_is_written_into_new_chapters_only(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_preferences(&folder, cx);
    let author = |shelf: &mut Shelf| {
        shelf.view(|view, _, _| ChapterDetails::of(view.page().document()).author)
    };
    shelf.point_and_click("preferences-Author");
    shelf.point_and_click("author-name");
    shelf.cx.simulate_input("Ann Lee");
    shelf.strike("escape");
    assert!(!shelf.has(DIALOG));
    assert_eq!(shelf.author_in_settings(), "Ann Lee");
    assert_eq!(author(&mut shelf), "");
    shelf.strike("ctrl-n");
    shelf.wait_for("the new chapter is open", |shelf| {
        author(shelf) == "Ann Lee"
    });
    finish(&mut shelf);
}

#[gpui::test]
fn every_option_takes_one_line(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_preferences(&folder, cx);
    shelf.point_and_click("preferences-Editing");
    let height = shelf.area("preference-Line numbers").unwrap().size.height;
    for option in [
        "preference-Paragraph bars",
        "preference-Table guides",
        "preference-Automatic table settings",
        "preference-Settings follow cursor",
        "preference-Always keep original look",
    ] {
        assert_eq!(shelf.area(option).unwrap().size.height, height, "{option}");
    }
    finish(&mut shelf);
}

#[gpui::test]
fn preferences_open_over_the_welcome_screen_and_change_it(cx: &mut TestAppContext) {
    const AT_START: &str = "Show this when Odist starts";
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.cx.simulate_resize(size(px(1300.0), px(850.0)));
    shelf.strike("ctrl-shift-p");
    shelf.cx.simulate_input("Welcome screen");
    shelf.strike("enter");
    assert!(shelf.has(AT_START));
    let was_on = shelf.is_turned_on(Switch::WelcomeScreen);
    shelf.strike(OPEN);
    shelf.point_and_click("preferences-Start");
    shelf.point_and_click("preference-Show the welcome screen");
    assert_ne!(shelf.is_turned_on(Switch::WelcomeScreen), was_on);
    shelf.point_and_click("Done");
    assert!(!shelf.has(DIALOG) && shelf.has(AT_START));
    shelf.point_and_click(AT_START);
    assert_eq!(shelf.is_turned_on(Switch::WelcomeScreen), was_on);
    finish(&mut shelf);
}

fn written(file: &std::path::Path) -> String {
    std::fs::read_to_string(file).unwrap()
}

#[gpui::test]
fn preferences_travel_in_a_file_and_the_earlier_ones_are_kept(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let file = folder.book().with_file_name("mine.json");
    let mut shelf = in_a_chapter(&folder, cx);
    let data = folder.0.join("data");
    let keymap = data.join("keymap.json");
    let earlier = data.join("preferences-before-import.json");
    let mappings = data.join("vimrc.txt");
    std::fs::write(&mappings, "nmap Q dw").unwrap();
    let own_keys = r#"{"shortcuts": {"editor.format.bold": "F9"}}"#;
    std::fs::write(&keymap, own_keys).unwrap();
    shelf.act(|project, _, _| project.settings().unwrap().set_palette("nord"));
    shelf.strike("ctrl-alt-,");
    shelf.will_choose(file.clone());
    shelf.point_and_click("Export…");
    shelf.wait_for("the file is there", |_| file.is_file());
    assert!(written(&file).contains("nord") && written(&file).contains("F9"));

    std::fs::remove_file(&keymap).unwrap();
    std::fs::remove_file(&mappings).unwrap();
    shelf.act(|project, _, _| project.settings().unwrap().set_palette("gruvbox"));
    shelf.will_choose(file.clone());
    shelf.point_and_click("Import…");
    shelf.wait_for("the import is told", |shelf| {
        let told = shelf.messages();
        told.iter()
            .any(|text| text.starts_with("Preferences imported"))
    });
    assert!(shelf.has(DIALOG));
    let worn = shelf.cx.read(Theme::of);
    let nord = PALETTES.iter().find(|known| known.id == "nord").unwrap();
    let nord = [true, false].map(|is_dark| Theme::new(nord, is_dark, false).background);
    assert!(nord.contains(&worn.background));
    assert!(written(&keymap).contains("F9"));
    assert_eq!(written(&mappings), "nmap Q dw");
    assert!(written(&earlier).contains("gruvbox"));
    shelf.strike("escape");
    finish(&mut shelf);
}

#[gpui::test]
fn a_file_without_preferences_changes_nothing_and_says_why(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let file = folder.book().with_file_name("other.json");
    std::fs::write(&file, "{}").unwrap();
    let mut shelf = in_a_chapter(&folder, cx);
    let before = shelf.cx.read(Theme::of);
    shelf.strike("ctrl-alt-,");
    shelf.will_choose(file);
    shelf.point_and_click("Import…");
    let problem = shelf.wait_for_problem();
    assert!(problem.text.contains("no preferences"));
    assert!(!shelf.has(DIALOG) && shelf.has("problem-The preferences were not imported"));
    assert_eq!(shelf.cx.read(Theme::of), before);
    let earlier = folder.0.join("data").join("preferences-before-import.json");
    assert!(!earlier.exists());
    shelf.strike("enter");
    finish(&mut shelf);
}
