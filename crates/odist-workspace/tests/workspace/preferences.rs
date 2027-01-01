use crate::computer_settings::Computer;
use odist_commands::{Command, EDITOR_OPTIONS, MENUS, Menu, MenuItem};
use odist_workspace::{
    InterfaceStyle, LARGEST_ZOOM, LightOrDark, SMALLEST_ZOOM, SidePanel, Switch, Transparency,
    USUAL_PANEL_WIDTH, WIDEST_PANEL, WindowBackground, larger_zoom, smaller_zoom,
};
use std::collections::BTreeSet;

const ON_AT_FIRST: [Switch; 14] = [
    Switch::MarkdownShortcuts,
    Switch::CursorBlinks,
    Switch::MenuBar,
    Switch::Toolbar,
    Switch::StatusBar,
    Switch::FirstPageAlone,
    Switch::RelativeLineNumbers,
    Switch::ParagraphBars,
    Switch::PanelFollowsCursor,
    Switch::Spelling,
    Switch::Comments,
    Switch::VimKeyHints,
    Switch::VimDisplayLines,
    Switch::WelcomeScreen,
];

const NOT_PREFERENCES: [&str; 10] = [
    "view.sidebar.toggle",
    "view.outline.toggle",
    "view.minimap.toggle",
    "view.links.toggle",
    "view.pageless.toggle",
    "view.footnotesOnPages.toggle",
    "view.pageSetup.toggle",
    "view.distractionFree.toggle",
    "view.theme.toggle",
    "view.theme.system",
];

fn switches_in(menu: &Menu) -> Vec<&'static str> {
    let entries = menu.items.iter().filter_map(|item| match item {
        MenuItem::Entry(entry) if entry.is_switch => Some(entry.command),
        _ => None,
    });
    entries.collect()
}

#[test]
fn switches_start_as_described_and_vim_is_off() {
    let window = Computer::new().window();
    for switch in Switch::ALL {
        let expected = ON_AT_FIRST.contains(&switch);
        assert_eq!(window.is_on(switch), expected, "{switch:?}");
    }
}

#[test]
fn each_switch_is_kept_by_itself() {
    let computer = Computer::new();
    for turned in Switch::ALL {
        let window = computer.window();
        let before = Switch::ALL.map(|switch| window.is_on(switch));
        window.turn(turned, !window.is_on(turned));
        window.close().unwrap();
        let window = computer.window();
        for (switch, was_on) in Switch::ALL.into_iter().zip(before) {
            let expected = was_on != (switch == turned);
            assert_eq!(window.is_on(switch), expected, "{turned:?} {switch:?}");
        }
    }
}

#[test]
fn switches_name_the_commands_that_turn_them() {
    let commands: Vec<_> = Switch::ALL
        .into_iter()
        .filter_map(|switch| Some((switch, switch.command()?)))
        .collect();
    for (switch, id) in &commands {
        assert!(Command::find(id).is_some(), "{id}");
        assert_eq!(Switch::of_command(id), Some(*switch));
    }
    assert_eq!(Switch::of_command("editor.undo"), None);
    let in_menus: BTreeSet<_> = MENUS
        .iter()
        .filter(|menu| ["View", "Tools"].contains(&menu.title))
        .chain([&EDITOR_OPTIONS])
        .flat_map(switches_in)
        .filter(|id| !NOT_PREFERENCES.contains(id))
        .collect();
    for id in in_menus {
        assert!(Switch::of_command(id).is_some(), "{id}");
    }
}

#[test]
fn colours_zoom_and_the_author_are_kept() {
    let computer = Computer::new();
    let window = computer.window();
    assert_eq!(window.light_or_dark(), LightOrDark::System);
    assert_eq!(window.palette(), None);
    assert_eq!(window.zoom(), 1.0);
    assert_eq!(window.author_name(), "");
    window.set_light_or_dark(LightOrDark::Dark);
    window.set_palette("nord");
    window.set_zoom(1.25);
    window.set_author_name("  Ada \t Lovelace\n");
    let id = window.author_id();
    window.close().unwrap();
    let window = computer.window();
    assert_eq!(window.light_or_dark(), LightOrDark::Dark);
    assert_eq!(window.palette().as_deref(), Some("nord"));
    assert_eq!(window.zoom(), 1.25);
    assert_eq!(window.author_name(), "Ada Lovelace");
    assert_eq!(window.author_id(), id);
}

#[test]
fn zoom_stays_within_its_limits() {
    let window = Computer::new().window();
    for (wanted, expected) in [
        (0.0, SMALLEST_ZOOM),
        (99.0, LARGEST_ZOOM),
        (f64::NAN, 1.0),
        (f64::INFINITY, LARGEST_ZOOM),
    ] {
        window.set_zoom(wanted);
        assert_eq!(window.zoom(), expected, "{wanted}");
    }
}

#[test]
fn the_width_of_each_panel_is_kept_within_its_limits() {
    let computer = Computer::new();
    let window = computer.window();
    for panel in [SidePanel::Chapters, SidePanel::Settings] {
        assert_eq!(window.panel_width(panel), USUAL_PANEL_WIDTH);
        assert!(!window.has_own_panel_width(panel));
        for (wanted, expected) in [
            (0.0, panel.narrowest()),
            (9999.0, WIDEST_PANEL),
            (f32::NAN, USUAL_PANEL_WIDTH),
            (450.4, 450.0),
        ] {
            window.set_panel_width(panel, wanted);
            assert_eq!(window.panel_width(panel), expected, "{wanted}");
        }
    }
    window.reset_panel_width(SidePanel::Settings);
    window.close().unwrap();
    let window = computer.window();
    assert_eq!(window.panel_width(SidePanel::Chapters), 450.0);
    assert!(window.has_own_panel_width(SidePanel::Chapters));
    assert_eq!(window.panel_width(SidePanel::Settings), USUAL_PANEL_WIDTH);
}

#[test]
fn zoom_moves_in_steps_also_from_between_them() {
    let ups = [(1.0, 1.1), (0.93, 1.0), (1.1, 1.25), (3.0, 4.0), (4.0, 4.0)];
    let downs = [
        (1.0, 0.9),
        (0.93, 0.9),
        (1.25, 1.1),
        (0.33, 0.25),
        (0.25, 0.25),
    ];
    for (from, to) in ups {
        assert_eq!(larger_zoom(from), to, "{from}");
    }
    for (from, to) in downs {
        assert_eq!(smaller_zoom(from), to, "{from}");
    }
}

#[test]
fn turning_vim_mode_off_keeps_its_extension() {
    let computer = Computer::new();
    let window = computer.window();
    let state = || [Switch::VimExtension, Switch::Vim].map(|switch| window.is_in_use(switch));
    window.flip(Switch::VimExtension);
    assert_eq!(state(), [true, true]);
    window.flip(Switch::Vim);
    assert_eq!(state(), [true, false]);
    window.flip(Switch::VimExtension);
    assert_eq!(state(), [false, false]);
    window.flip(Switch::Vim);
    assert_eq!(state(), [true, true]);
    window.flip(Switch::VimExtension);
    assert_eq!(state(), [false, false]);
    window.close().unwrap();
}

#[test]
fn vim_that_was_on_in_an_older_version_is_an_extension_in_use() {
    let computer = Computer::new();
    let window = computer.window();
    window.turn(Switch::Vim, true);
    assert!(window.is_in_use(Switch::VimExtension));
    window.flip(Switch::Vim);
    assert!(window.is_in_use(Switch::VimExtension));
    window.close().unwrap();
}

#[test]
fn the_look_of_the_window_is_kept_and_starts_plain() {
    let computer = Computer::new();
    let window = computer.window();
    assert_eq!(window.interface_style(), InterfaceStyle::Standard);
    assert_eq!(window.window_background(), WindowBackground::Solid);
    assert_eq!(window.transparency(), Transparency::Low);
    assert_eq!(window.accent(), None);
    window.set_interface_style(InterfaceStyle::Blocky);
    window.set_window_background(WindowBackground::Tinted);
    window.set_transparency(Transparency::Highest);
    window.set_accent("teal");
    assert_eq!(window.own_accent(), None);
    window.set_own_accent(0x0000_ab9f);
    assert!(window.own_colors().is_empty());
    window.set_own_colors(&[0x0012_ab34, 0]);
    window.close().unwrap();
    let window = computer.window();
    assert_eq!(window.interface_style(), InterfaceStyle::Blocky);
    assert_eq!(window.window_background(), WindowBackground::Tinted);
    assert_eq!(window.transparency(), Transparency::Highest);
    assert_eq!(window.accent().as_deref(), Some("teal"));
    assert_eq!(window.own_accent(), Some(0x0000_ab9f));
    assert_eq!(window.own_colors(), [0x0012_ab34, 0]);
    window.close().unwrap();
}
