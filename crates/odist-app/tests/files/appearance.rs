use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::{TestAppContext, px, size};
use odist_app::editor::{Cursor, Shared};
use odist_app::theme::{ACCENTS, InterfaceFont, SYSTEM_FONT, Theme};
use odist_core::ColorChoice;
use odist_layout::CaretShape;
use odist_workspace::{CursorColor, Switch, WindowBackground};

const OPEN: &str = "ctrl-alt-,";
const TOOLBAR: &str = "toolbar";

fn in_a_wide_window(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    let shelf = in_a_chapter(folder, cx);
    shelf.cx.simulate_resize(size(px(1300.0), px(900.0)));
    shelf
}

fn theme(shelf: &mut Shelf) -> Theme {
    shelf.cx.run_until_parked();
    shelf.cx.read(Theme::of)
}

fn run(shelf: &mut Shelf, name: &str) {
    shelf.strike("ctrl-shift-p");
    shelf.cx.simulate_input(name);
    shelf.strike("enter");
}

#[gpui::test]
fn accent_style_and_background_are_chosen_with_the_mouse_and_kept(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    let before = theme(&mut shelf);
    shelf.strike(OPEN);
    for choice in [
        "preference-Purple",
        "preference-Round",
        "preference-Translucent",
    ] {
        shelf.point_and_click(choice);
    }
    let chosen = theme(&mut shelf);
    assert_ne!(chosen.accent, before.accent);
    assert!(chosen.radius > before.radius);
    assert_eq!(chosen.window, WindowBackground::Translucent);
    assert!(chosen.bar.a < 1.0 && chosen.popup.a == 1.0);
    shelf.strike("escape");
    finish(&mut shelf);
    let mut again = Shelf::in_main_window(&folder, cx);
    again.open_book(&folder);
    assert_eq!(theme(&mut again), chosen);
    run(&mut again, "Accent: Like the scheme");
    run(&mut again, "Interface style: Standard");
    run(&mut again, "Background: Solid");
    assert_eq!(theme(&mut again), before);
    finish(&mut again);
}

#[gpui::test]
fn a_row_of_choices_is_walked_by_keyboard(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    let before = theme(&mut shelf);
    shelf.strike(OPEN);
    shelf.point_and_click("preference-Like the scheme");
    shelf.strike("right");
    let blue = theme(&mut shelf);
    assert_ne!(blue.accent, before.accent);
    shelf.strike("right left left left");
    assert_eq!(theme(&mut shelf), before);
    let steps = vec!["right"; ACCENTS.len()].join(" ");
    shelf.strike(&steps);
    let last = theme(&mut shelf);
    shelf.point_and_click("preference-Purple");
    assert_eq!(theme(&mut shelf), last);
    shelf.strike("escape");
    finish(&mut shelf);
}

#[gpui::test]
fn a_background_this_computer_cannot_draw_is_neither_offered_nor_worn(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    run(&mut shelf, "Background: Tinted");
    assert_eq!(theme(&mut shelf).window, WindowBackground::Tinted);
    shelf.has_tint.set(false);
    run(&mut shelf, "Interface style: Blocky");
    assert_eq!(theme(&mut shelf).window, WindowBackground::Solid);
    shelf.strike(OPEN);
    shelf.point_and_click("preference-Tinted");
    assert_eq!(theme(&mut shelf).window, WindowBackground::Solid);
    shelf.point_and_click("preference-Solid");
    shelf.strike("right");
    assert_eq!(theme(&mut shelf).window, WindowBackground::Translucent);
    shelf.strike("escape");
    finish(&mut shelf);
}

#[gpui::test]
fn the_transparency_is_chosen_with_mouse_keys_and_commands_and_kept(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    let solid = theme(&mut shelf);
    run(&mut shelf, "Transparency: Highest");
    assert_eq!(theme(&mut shelf), solid);
    shelf.strike("escape");
    shelf.strike(OPEN);
    assert!(!shelf.has("preference-High"));
    shelf.point_and_click("preference-Translucent");
    let low = theme(&mut shelf);
    shelf.point_and_click("preference-High");
    let high = theme(&mut shelf);
    assert!(high.bar.a < low.bar.a && high.popup.a == 1.0);
    shelf.strike("right");
    let highest = theme(&mut shelf);
    assert!(highest.bar.a < high.bar.a);
    shelf.strike("escape");
    finish(&mut shelf);
    let mut again = Shelf::in_main_window(&folder, cx);
    again.open_book(&folder);
    assert_eq!(theme(&mut again), highest);
    run(&mut again, "Transparency: Low");
    assert_eq!(theme(&mut again), low);
    run(&mut again, "Background: Solid");
    assert_eq!(theme(&mut again), solid);
    finish(&mut again);
}

#[gpui::test]
fn the_text_stays_in_its_place_when_the_bars_become_translucent(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    if !shelf.has("sidebar") {
        shelf.strike("f9");
    }
    assert!(shelf.has("sidebar"));
    let before = shelf.cx.debug_bounds("scroll-bar");
    run(&mut shelf, "Background: Translucent");
    assert_eq!(shelf.cx.debug_bounds("scroll-bar"), before);
    finish(&mut shelf);
}

#[gpui::test]
fn the_toolbar_can_be_hidden_and_its_lists_still_open(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    assert!(shelf.has(TOOLBAR));
    shelf.choose_in_submenu("menu-View", "option-view.toolbar.toggle");
    assert!(!shelf.has(TOOLBAR) && !shelf.is_turned_on(Switch::Toolbar));
    run(&mut shelf, "Font…");
    assert!(shelf.has("chooser"));
    shelf.strike("escape");
    assert!(!shelf.has("chooser") && shelf.is_text_focused());
    run(&mut shelf, "Toolbar");
    assert!(shelf.has(TOOLBAR));
    finish(&mut shelf);
}

#[gpui::test]
fn an_own_accent_is_mixed_in_a_window_of_its_own_and_kept(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    let before = theme(&mut shelf);
    run(&mut shelf, "Accent: Your own");
    assert!(shelf.has("preferences-dialog") && shelf.has("color-mixer"));
    shelf.point_and_click("mixer-hue");
    shelf.strike("shift-right");
    assert_eq!(theme(&mut shelf), before);
    shelf.strike("escape");
    assert!(shelf.has("preferences-dialog") && !shelf.has("colors"));
    assert_eq!(theme(&mut shelf), before);
    shelf.point_and_click("preference-Your own colour");
    shelf.point_and_click("mixer-hue");
    shelf.point_and_click("Use");
    let mixed = theme(&mut shelf);
    assert_ne!(mixed.accent, before.accent);
    shelf.point_and_click("preference-Blue");
    assert_ne!(theme(&mut shelf), mixed);
    shelf.point_and_click("preference-Your own colour");
    shelf.point_and_click("Use");
    assert_eq!(theme(&mut shelf), mixed);
    shelf.strike("escape");
    finish(&mut shelf);
    let mut again = Shelf::in_main_window(&folder, cx);
    again.open_book(&folder);
    assert_eq!(theme(&mut again), mixed);
    finish(&mut again);
}

fn saved_colours(shelf: &mut Shelf) -> Vec<u32> {
    let project = shelf.project.clone();
    shelf
        .cx
        .read(|cx| project.read(cx).settings().unwrap().own_colors())
}

#[gpui::test]
fn a_mixed_colour_is_saved_for_every_place_and_removed_again(cx: &mut TestAppContext) {
    const SAVED: &str = "swatch-#12ab34";
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    shelf.resize(1900.0);
    shelf.select(0, 2);
    shelf.point_and_click("tool-text-colors");
    assert!(!shelf.has("color-mixer"));
    shelf.strike("tab");
    shelf.cx.simulate_input("#12ab34");
    shelf.point_and_click("Picker");
    assert!(shelf.has("color-mixer") && !shelf.has(SAVED));
    shelf.point_and_click("Save");
    shelf.point_and_click("Save");
    assert!(shelf.has("colors") && shelf.has(SAVED));
    assert_eq!(saved_colours(&mut shelf), [0x0012_ab34]);
    shelf.point_and_click(SAVED);
    let color = ColorChoice::from_text("#12ab34").unwrap();
    assert_eq!(shelf.formatting().color, Shared::Every(color));
    shelf.strike("ctrl-s");
    finish(&mut shelf);

    let mut again = Shelf::in_main_window(&folder, cx);
    again.open_book(&folder);
    again.resize(1900.0);
    again.select(0, 2);
    again.point_and_click("tool-highlights");
    assert!(again.has(SAVED));
    again.strike("left delete");
    assert!(again.has("colors") && !again.has(SAVED));
    assert!(saved_colours(&mut again).is_empty());
    again.strike("escape");
    finish(&mut again);
}

#[gpui::test]
fn the_picker_is_walked_with_tab_and_used_by_keyboard(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    shelf.resize(1900.0);
    shelf.select(0, 2);
    shelf.point_and_click("tool-text-colors");
    shelf.strike("tab tab enter");
    shelf.release("enter");
    assert!(shelf.has("color-mixer"));
    shelf.strike("shift-left shift-down tab right tab enter");
    shelf.release("enter");
    assert!(!shelf.has("colors"));
    assert!(matches!(
        shelf.formatting().color,
        Shared::Every(ColorChoice::Exact(_))
    ));
    finish(&mut shelf);
}

#[gpui::test]
fn a_contrast_scheme_keeps_the_window_solid(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    run(&mut shelf, "Background: Translucent");
    run(&mut shelf, "Colour scheme: High contrast");
    assert_eq!(theme(&mut shelf).window, WindowBackground::Solid);
    run(&mut shelf, "Colour scheme: Odist");
    assert_eq!(theme(&mut shelf).window, WindowBackground::Translucent);
    finish(&mut shelf);
}

fn height_of(shelf: &mut Shelf, name: &'static str) -> f32 {
    shelf.cx.run_until_parked();
    let bounds = shelf.cx.debug_bounds(name).unwrap();
    f32::from(bounds.size.height)
}

fn is_near(one: f32, other: f32) -> bool {
    (one - other).abs() <= 1.0
}

#[gpui::test]
fn the_interface_grows_while_pages_keep_their_zoom(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    shelf.cx.simulate_resize(size(px(2000.0), px(1300.0)));
    let button = height_of(&mut shelf, "tool-text-colors");
    let zoom = |shelf: &mut Shelf| {
        let project = shelf.project.clone();
        shelf
            .cx
            .read(|cx| project.read(cx).settings().unwrap().zoom())
    };
    let before = zoom(&mut shelf);
    for (name, scale) in [
        ("Largest", 2.0),
        ("Very large", 1.5),
        ("Large", 1.25),
        ("Small", 0.9),
        ("Normal", 1.0),
    ] {
        run(&mut shelf, &format!("Interface size: {name}"));
        let now = height_of(&mut shelf, "tool-text-colors");
        assert!(is_near(now, button * scale), "{name}: {now}");
        assert_eq!(zoom(&mut shelf), before);
    }
    finish(&mut shelf);
}

#[gpui::test]
fn a_large_interface_is_used_with_the_mouse_and_kept(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    shelf.cx.simulate_resize(size(px(2000.0), px(1300.0)));
    let button = height_of(&mut shelf, "tool-text-colors");
    shelf.strike(OPEN);
    shelf.point_and_click("preference-Very large");
    shelf.point_and_click("preference-Dark");
    shelf.point_and_click("preference-Purple");
    let worn = theme(&mut shelf);
    assert!(worn.is_dark);
    shelf.point_and_click("Done");
    assert!(!shelf.has("preferences-dialog"));
    shelf.select(0, 2);
    shelf.point_and_click("tool-text-colors");
    shelf.point_and_click("swatch-Red");
    let red = ColorChoice::from_text("red").unwrap();
    assert_eq!(shelf.formatting().color, Shared::Every(red));
    shelf.strike("ctrl-s");
    finish(&mut shelf);
    let mut again = Shelf::in_main_window(&folder, cx);
    again.open_book(&folder);
    again.cx.simulate_resize(size(px(2000.0), px(1300.0)));
    let now = height_of(&mut again, "tool-text-colors");
    assert!(is_near(now, button * 1.5), "{now}");
    run(&mut again, "Interface size: Normal");
    finish(&mut again);
}

#[gpui::test]
fn a_small_window_limits_the_size_until_it_has_room(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    let bar = height_of(&mut shelf, "menu-File");
    run(&mut shelf, "Interface size: Largest");
    for (width, height, scale) in [
        (960.0, 900.0, 1.5),
        (640.0, 900.0, 1.0),
        (1500.0, 400.0, 1.25),
        (1500.0, 900.0, 2.0),
    ] {
        shelf.cx.simulate_resize(size(px(width), px(height)));
        let now = height_of(&mut shelf, "menu-File");
        assert!(is_near(now, bar * scale), "{width}: {now} of {bar}");
        shelf.strike(OPEN);
        assert!(shelf.has("preferences-dialog"));
        shelf.point_and_click("Done");
        assert!(!shelf.has("preferences-dialog"), "{width}");
    }
    run(&mut shelf, "Interface size: Normal");
    finish(&mut shelf);
}

#[gpui::test]
fn a_compact_interface_has_lower_rows_and_the_same_uses(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    let names = ["tool-text-colors", TOOLBAR];
    let before = names.map(|name| height_of(&mut shelf, name));
    run(&mut shelf, "Compact interface");
    let compact = names.map(|name| height_of(&mut shelf, name));
    for (now, before) in compact.into_iter().zip(before) {
        assert!((24.0..before).contains(&now), "{now} of {before}");
    }
    shelf.select(0, 2);
    shelf.point_and_click("tool-text-colors");
    shelf.point_and_click("swatch-Red");
    let red = ColorChoice::from_text("red").unwrap();
    assert_eq!(shelf.formatting().color, Shared::Every(red));
    shelf.strike("ctrl-s");
    finish(&mut shelf);
    let mut again = Shelf::in_main_window(&folder, cx);
    again.open_book(&folder);
    again.cx.simulate_resize(size(px(1300.0), px(900.0)));
    assert_eq!(names.map(|name| height_of(&mut again, name)), compact);
    again.strike(OPEN);
    again.point_and_click("preference-Compact");
    again.point_and_click("Done");
    assert_eq!(names.map(|name| height_of(&mut again, name)), before);
    finish(&mut again);
}

fn worn_font(shelf: &mut Shelf) -> String {
    shelf.cx.run_until_parked();
    let InterfaceFont(family) = shelf.cx.read(InterfaceFont::of);
    family.to_string()
}

#[gpui::test]
fn the_font_of_the_interface_is_chosen_and_given_back(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    assert_eq!(worn_font(&mut shelf), SYSTEM_FONT);
    shelf.strike(OPEN);
    shelf.point_and_click("interface-font");
    assert!(shelf.has("chooser") && shelf.has("choice-System font"));
    shelf.cx.simulate_input("serif noto");
    shelf.strike("enter");
    assert!(!shelf.has("chooser") && shelf.has("preferences-dialog"));
    assert_eq!(worn_font(&mut shelf), "Noto Serif");
    let widgets = shelf
        .cx
        .read(|cx| gpui_component::Theme::global(cx).font_family.clone());
    assert_eq!(widgets, "Noto Serif");
    shelf.point_and_click("Done");
    finish(&mut shelf);

    let mut again = Shelf::in_main_window(&folder, cx);
    again.open_book(&folder);
    assert_eq!(worn_font(&mut again), "Noto Serif");
    run(&mut again, "Interface font…");
    assert!(again.has("chooser"));
    again.strike("escape");
    assert!(!again.has("chooser") && again.has("preferences-dialog"));
    again.strike("escape");
    run(&mut again, "Interface font…");
    again.cx.simulate_input("system font");
    again.strike("enter");
    assert_eq!(worn_font(&mut again), SYSTEM_FONT);
    again.strike("escape");
    finish(&mut again);
}

#[gpui::test]
fn the_cursor_is_chosen_with_mouse_and_commands_and_kept(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    let cursor = |shelf: &mut Shelf| {
        shelf.cx.run_until_parked();
        shelf.cx.read(Cursor::of)
    };
    assert_eq!(cursor(&mut shelf), Cursor::default());
    shelf.strike(OPEN);
    shelf.point_and_click("preferences-Editing");
    for choice in [
        "preference-Block",
        "preference-Thick",
        "preference-Text",
        "preference-Blinking",
    ] {
        shelf.point_and_click(choice);
    }
    let chosen = Cursor {
        shape: CaretShape::Block,
        thickness: 4.0,
        color: CursorColor::Text,
        own_color: None,
        blinks: false,
    };
    assert_eq!(cursor(&mut shelf), chosen);
    shelf.point_and_click("Done");
    run(&mut shelf, "Cursor: Underline");
    run(&mut shelf, "Cursor thickness: Thin");
    run(&mut shelf, "Cursor colour: Your own…");
    assert!(shelf.has("color-mixer"));
    shelf.point_and_click("Use");
    assert!(!shelf.has("color-mixer") && shelf.has("preferences-dialog"));
    shelf.point_and_click("Done");
    let kept = cursor(&mut shelf);
    assert_eq!((kept.shape, kept.thickness), (CaretShape::Underline, 1.0));
    assert!(kept.color == CursorColor::Own && kept.own_color.is_some());
    finish(&mut shelf);

    let mut again = Shelf::in_main_window(&folder, cx);
    again.open_book(&folder);
    assert_eq!(cursor(&mut again), kept);
    run(&mut again, "Vim Mode extension");
    assert_eq!(cursor(&mut again).shape, CaretShape::Bar);
    run(&mut again, "Vim Mode extension");
    assert_eq!(cursor(&mut again).shape, CaretShape::Underline);
    finish(&mut again);
}

#[gpui::test]
fn strong_borders_belong_to_every_style_and_come_with_blocky(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    let usual = theme(&mut shelf).border;
    run(&mut shelf, "Interface style: Blocky");
    let strong = theme(&mut shelf).border;
    assert_ne!(strong, usual);
    run(&mut shelf, "Interface style: Round");
    assert_eq!(theme(&mut shelf).border, usual);
    run(&mut shelf, "Strong borders");
    assert_eq!(theme(&mut shelf).border, strong);
    shelf.strike(OPEN);
    shelf.point_and_click("preference-Strong borders");
    assert_eq!(theme(&mut shelf).border, usual);
    shelf.strike("escape");
    run(&mut shelf, "Interface style: Blocky");
    assert_eq!(theme(&mut shelf).border, usual);
    finish(&mut shelf);
}
