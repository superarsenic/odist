use crate::boxes::in_a_large_window;
use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use crate::vim::in_vim;
use gpui::{TestAppContext, px, size};
use scribe_app::editor::Shared;
use scribe_core::style::{CharacterLook, CharacterStyles};
use scribe_core::{CharacterStyleRef, ColorChoice, Look, NamedColor};

const CHOOSE: &str = "ctrl-alt-k";
const OPEN_STYLES: &str = "ctrl-alt-s";
const TEXT: &str = "She whispered Moonfire and left.";
const SAMPLE: &str = "The storm had passed by morning, and the lighthouse stood quiet above the bay. She counted the waves, then the ships, and at last the days since anyone had written.";

impl Shelf {
    pub fn styled_runs(&mut self) -> Vec<(u32, Option<CharacterStyleRef>)> {
        self.on_page(|page| {
            let block = page.document().first_block().unwrap();
            let runs = block.text().unwrap().runs().iter();
            runs.map(|run| (run.length, run.marks.style)).collect()
        })
    }

    fn shown_style(&mut self) -> Shared<CharacterStyleRef> {
        self.on_page(|page| page.character_style())
    }

    fn character_styles(&mut self) -> CharacterStyles {
        self.cx.run_until_parked();
        self.cx
            .read(|cx| self.project.read(cx).styles().characters.clone())
    }

    fn character_look(&mut self, style: CharacterStyleRef) -> CharacterLook {
        self.character_styles().look(style).unwrap()
    }

    pub fn own_character_style(&mut self) -> Option<CharacterStyleRef> {
        let styles = self.character_styles();
        let mut keys = styles.keys();
        keys.find(|key| matches!(key, CharacterStyleRef::Custom(_)))
    }

    fn previews_in(&mut self, font: &str) -> bool {
        let selector = format!("preview-{font}: {SAMPLE}");
        self.has(Box::leak(selector.into_boxed_str()))
    }

    pub fn show_character_styles(&mut self) {
        self.strike(OPEN_STYLES);
        self.point_and_click("styles-tab-Character");
    }
}

pub fn with_a_sentence(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    let mut shelf = in_a_large_window(folder, cx);
    shelf.strike("ctrl-a");
    shelf.cx.simulate_input(TEXT);
    shelf.cx.run_until_parked();
    shelf
}

#[gpui::test]
fn character_styles_are_found_by_name_and_applied_from_the_keyboard(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_vim(&folder, cx);
    shelf.feed("ione two three\u{1b}0wve ftt");
    assert!(shelf.has("palette"));
    let titles = shelf.offered_titles();
    let titles: Vec<_> = titles.iter().map(|(title, _)| title.as_str()).collect();
    assert_eq!(titles, ["Emphasis", "Strong", "Code"]);
    shelf.cx.simulate_input("str");
    shelf.strike("enter");
    let strong = Some(CharacterStyleRef::Strong);
    assert_eq!(shelf.styled_runs(), [(4, None), (3, strong), (6, None)]);
    shelf.feed("\u{1b}");
    shelf.select_text(4, 7);
    shelf.command("editor.character.choose");
    let current = ("Strong".to_owned(), "current".to_owned());
    assert!(shelf.offered_titles().contains(&current));
    shelf.cx.simulate_input("no character");
    shelf.strike("enter");
    assert_eq!(shelf.styled_runs(), [(13, None)]);
    finish(&mut shelf);
}

#[gpui::test]
fn a_style_replaces_another_one_and_goes_when_applied_again(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_a_sentence(&folder, cx);
    let (emphasis, code) = (CharacterStyleRef::Emphasis, CharacterStyleRef::Code);
    shelf.select_text(4, 13);
    shelf.command("editor.character.apply.emphasis");
    shelf.command("editor.format.bold");
    assert_eq!(shelf.shown_style(), Shared::Every(emphasis));
    shelf.command("editor.character.apply.code");
    let runs = [(4, None), (9, Some(code)), (19, None)];
    assert_eq!(shelf.styled_runs(), runs);
    let look = shelf.on_page(|page| page.look());
    assert!(look.contains(Look::BOLD));
    shelf.select_text(0, 13);
    assert_eq!(shelf.shown_style(), Shared::Mixed);
    shelf.select_text(4, 13);
    shelf.command("editor.character.apply.code");
    assert_eq!(shelf.shown_style(), Shared::None);
    shelf.command("editor.undo");
    assert_eq!(shelf.styled_runs(), runs);
    shelf.select_text(4, 13);
    shelf.command("editor.format.clear");
    assert_eq!(shelf.styled_runs(), [(32, None)]);
    finish(&mut shelf);
}

#[gpui::test]
fn a_style_chosen_with_nothing_selected_is_for_what_is_typed_next(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.strike("ctrl-end");
    shelf.strike(CHOOSE);
    shelf.strike("enter");
    shelf.cx.simulate_input("ab");
    let emphasis = Some(CharacterStyleRef::Emphasis);
    assert_eq!(shelf.styled_runs(), [(4, None), (2, emphasis)]);
    finish(&mut shelf);
}

#[gpui::test]
fn the_styles_window_makes_a_character_style(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_a_sentence(&folder, cx);
    shelf.show_character_styles();
    assert!(shelf.has("style-row-Emphasis"));
    assert!(!shelf.has("styles-field-Based on"));
    shelf.point_and_click("New");
    shelf.strike("ctrl-a");
    shelf.cx.simulate_input("Spell");
    shelf.strike("enter");
    let spell = shelf.own_character_style().unwrap();
    let styles = shelf.character_styles();
    assert_eq!(styles.name(spell).as_deref(), Some("Spell"));
    assert_eq!(styles.based_on(spell), Some(CharacterStyleRef::Emphasis));
    shelf.point_and_click("styles-Italic");
    shelf.point_and_click("styles-Bold");
    shelf.point_and_click("field-Colour");
    shelf.point_and_click("swatch-Blue");
    shelf.point_and_click("field-Highlight");
    shelf.point_and_click("swatch-Yellow");
    let look = shelf.character_look(spell);
    assert_eq!(look.look, Look::BOLD);
    assert_eq!(look.color, Some(ColorChoice::Named(NamedColor::Blue)));
    assert_eq!(look.highlight, Some(ColorChoice::Named(NamedColor::Yellow)));
    assert!(shelf.has("styles-changed-Letters"));
    shelf.point_and_click("styles-field-Based on");
    shelf.strike("up enter");
    assert_eq!(shelf.character_styles().based_on(spell), None);
    shelf.strike("escape");
    assert!(!shelf.has("styles-dialog"));

    shelf.select_text(14, 22);
    shelf.strike(CHOOSE);
    shelf.cx.simulate_input("spell");
    shelf.strike("enter");
    let runs = [(14, None), (8, Some(spell)), (10, None)];
    assert_eq!(shelf.styled_runs(), runs);
    shelf.act(|project, _, cx| {
        project.change_styles(
            |styles| {
                styles.characters.remove(spell);
            },
            cx,
        );
    });
    assert_eq!(shelf.shown_style(), Shared::None);
    assert_eq!(shelf.styled_runs(), runs);
    finish(&mut shelf);
}

#[gpui::test]
fn text_has_its_own_font_size_and_spacing_or_those_of_the_paragraph(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_a_sentence(&folder, cx);
    let emphasis = CharacterStyleRef::Emphasis;
    shelf.show_character_styles();
    assert!(shelf.previews_in("Noto Serif"));
    shelf.point_and_click("styles-font");
    shelf.cx.simulate_input("jetbrains");
    assert!(shelf.previews_in("JetBrains Mono"));
    assert_eq!(shelf.character_styles(), CharacterStyles::default());
    shelf.strike("enter");
    shelf.enter_number("styles-field-Size", "14.5");
    shelf.enter_number("styles-field-Letter spacing", "0.3");
    let look = shelf.character_look(emphasis);
    assert_eq!(look.font.as_deref(), Some("JetBrains Mono"));
    assert_eq!((look.size_tenths, look.letter_spacing), (Some(145), 0.3));
    shelf.point_and_click("Font as in the paragraph");
    shelf.point_and_click("Size as in the paragraph");
    let look = shelf.character_look(emphasis);
    assert_eq!((look.font, look.size_tenths), (None, None));
    shelf.point_and_click("Revert to default");
    assert_eq!(shelf.character_styles(), CharacterStyles::default());
    shelf.point_and_click("styles-field-Size");
    shelf.strike("ctrl-a");
    shelf.cx.simulate_input("20");
    shelf.point_and_click("style-row-Strong");
    assert_eq!(shelf.character_look(emphasis).size_tenths, Some(200));
    let strong = shelf.character_look(CharacterStyleRef::Strong);
    assert_eq!(strong.size_tenths, None);
    finish(&mut shelf);
}

#[gpui::test]
fn one_character_style_always_stays_and_deleted_ones_come_back(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_a_sentence(&folder, cx);
    shelf.show_character_styles();
    for _ in 0..3 {
        shelf.point_and_click("Delete");
    }
    let left: Vec<_> = shelf.character_styles().keys().collect();
    assert_eq!(left, [CharacterStyleRef::Code]);
    shelf.point_and_click("styles-tab-Paragraph");
    shelf.point_and_click("styles-tab-Character");
    assert!(shelf.previews_in("monospace"));
    shelf.point_and_click("Restore Emphasis");
    assert!(shelf.has("style-row-Emphasis"));
    finish(&mut shelf);
}

#[gpui::test]
fn the_text_tab_shows_and_changes_the_character_style(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_a_sentence(&folder, cx);
    shelf.cx.simulate_resize(size(px(1300.0), px(2200.0)));
    shelf.strike("ctrl-alt-shift-l");
    shelf.point_and_click("tool-settingsText");
    shelf.select_text(4, 13);
    shelf.point_and_click("field-Character style");
    shelf.strike("down down enter");
    let strong = Some(CharacterStyleRef::Strong);
    assert_eq!(shelf.styled_runs(), [(4, None), (9, strong), (19, None)]);
    shelf.select_text(0, 13);
    shelf.point_and_click("field-Character style");
    shelf.strike("down enter");
    assert_eq!(shelf.styled_runs(), [(32, None)]);
    finish(&mut shelf);
}
