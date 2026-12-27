use sanat_commands::{
    CHAPTER_MENU, COMMANDS, Command, Condition, EDITOR_OPTIONS, MENUS, Menu, MenuEntry, MenuItem,
    MenuRow, OUTLINE_MENU, PROJECT_MENU, ProjectEntry, SettingsTab, Shown, TEXT_MENU,
};
use serde_json::Value;
use std::collections::BTreeSet;

const MENUS_OF_CPP: &str = include_str!("reference/menus.json");

const SETTINGS_TABS: [SettingsTab; 3] = [SettingsTab::Page, SettingsTab::Text, SettingsTab::Table];

const IN_NO_MENU: [&str; 67] = [
    "editor.findNext",
    "editor.findPrevious",
    "editor.column.next",
    "editor.column.previous",
    "window.minimize",
    "window.toggleMaximized",
    "view.split.previous",
    "view.split.focusLeft",
    "view.split.focusRight",
    "view.split.focusUp",
    "view.split.focusDown",
    "editor.style.apply.footnote",
    "editor.style.apply.heading4",
    "editor.style.apply.heading5",
    "editor.style.apply.heading6",
    "editor.format.larger",
    "editor.format.smaller",
    "editor.callout.note",
    "editor.callout.tip",
    "editor.callout.warning",
    "editor.callout.sidebar",
    "editor.callout.read-aloud",
    "editor.table.insert",
    "editor.table.totalRow",
    "editor.table.stripedRows",
    "editor.table.stripedColumns",
    "editor.table.firstColumn",
    "editor.table.lastColumn",
    "editor.table.style.simple",
    "editor.table.style.plain",
    "editor.table.style.book",
    "editor.table.style.grey-header",
    "editor.table.style.grey-stripes",
    "editor.table.style.grey-lines",
    "editor.table.style.grey-grid",
    "editor.table.style.blue-header",
    "editor.table.style.blue-stripes",
    "editor.table.style.blue-lines",
    "editor.table.style.blue-grid",
    "editor.table.style.green-header",
    "editor.table.style.green-stripes",
    "editor.table.style.green-lines",
    "editor.table.style.green-grid",
    "editor.table.style.orange-header",
    "editor.table.style.orange-stripes",
    "editor.table.style.orange-lines",
    "editor.table.style.orange-grid",
    "editor.table.style.red-header",
    "editor.table.style.red-stripes",
    "editor.table.style.red-lines",
    "editor.table.style.red-grid",
    "editor.table.style.purple-header",
    "editor.table.style.purple-stripes",
    "editor.table.style.purple-lines",
    "editor.table.style.purple-grid",
    "workspace.nextChapter",
    "workspace.previousChapter",
    "workspace.chapter1",
    "workspace.chapter2",
    "workspace.chapter3",
    "workspace.chapter4",
    "workspace.chapter5",
    "workspace.chapter6",
    "workspace.chapter7",
    "workspace.chapter8",
    "workspace.lastChapter",
    "workspace.openSample",
];

#[derive(Debug, PartialEq)]
enum Row {
    Separator,
    Entry {
        command: String,
        label: String,
        is_switch: bool,
    },
    Submenu(String, Vec<Row>),
}

fn reference() -> Value {
    serde_json::from_str(MENUS_OF_CPP).unwrap()
}

const MARKED_IN_THIS_VERSION: [&str; 11] = [
    "editor.table.placeLeft",
    "editor.table.placeCenter",
    "editor.table.placeRight",
    "editor.table.rowBreaks",
    "editor.table.headerRow",
    "editor.table.alignTop",
    "editor.table.alignMiddle",
    "editor.table.alignBottom",
    "editor.table.textAcross",
    "editor.table.textUp",
    "editor.table.textDown",
];

fn rows_of_cpp(items: &Value) -> Vec<Row> {
    items.as_array().unwrap().iter().map(row_of_cpp).collect()
}

fn row_of_cpp(item: &Value) -> Row {
    let label = item["label"].as_str();
    if item["separator"] == true {
        Row::Separator
    } else if item["submenu"].is_array() {
        Row::Submenu(label.unwrap().to_owned(), rows_of_cpp(&item["submenu"]))
    } else {
        let command = item["command"].as_str().unwrap();
        Row::Entry {
            command: command.to_owned(),
            label: label
                .unwrap_or_else(|| Command::find(command).unwrap().title)
                .to_owned(),
            is_switch: item["toggle"] == true || MARKED_IN_THIS_VERSION.contains(&command),
        }
    }
}

fn rows(shown: Vec<MenuRow>) -> Vec<Row> {
    shown
        .into_iter()
        .map(|row| match row {
            MenuRow::Separator => Row::Separator,
            MenuRow::Entry(entry) => Row::Entry {
                command: entry.command.to_owned(),
                label: entry.label().to_owned(),
                is_switch: entry.is_switch,
            },
            MenuRow::Submenu(submenu) => {
                Row::Submenu(submenu.label.to_owned(), rows(submenu.rows(|_| true)))
            }
        })
        .collect()
}

fn commands_in(rows: &[Row]) -> Vec<&str> {
    rows.iter()
        .flat_map(|row| match row {
            Row::Separator => Vec::new(),
            Row::Entry { command, .. } => vec![command.as_str()],
            Row::Submenu(_, rows) => commands_in(rows),
        })
        .collect()
}

fn entries(items: &[MenuItem]) -> Vec<MenuEntry> {
    items
        .iter()
        .flat_map(|item| match item {
            MenuItem::Separator => Vec::new(),
            MenuItem::Entry(entry) => vec![*entry],
            MenuItem::Submenu(submenu) => entries(submenu.items),
            MenuItem::Part(_, part) => entries(part),
        })
        .collect()
}

fn all_menus() -> Vec<Menu> {
    MENUS
        .iter()
        .copied()
        .chain([EDITOR_OPTIONS, TEXT_MENU, CHAPTER_MENU, OUTLINE_MENU])
        .chain(SETTINGS_TABS.map(SettingsTab::menu))
        .collect()
}

fn project_entries() -> Vec<MenuEntry> {
    PROJECT_MENU
        .iter()
        .filter_map(|entry| match entry {
            ProjectEntry::Entry(entry) => Some(*entry),
            ProjectEntry::RecentProjects => None,
        })
        .collect()
}

fn every_entry() -> Vec<MenuEntry> {
    all_menus()
        .iter()
        .flat_map(|menu| entries(menu.items))
        .chain(project_entries())
        .collect()
}

fn text_menu(on_link: bool, on_image: bool, in_table: bool) -> Vec<Row> {
    rows(TEXT_MENU.rows(|condition| match condition {
        Condition::OnLink => on_link,
        Condition::OnImage => on_image,
        Condition::InTable => in_table,
        other => panic!("{other:?}"),
    }))
}

fn every_text_menu() -> Vec<((bool, bool, bool), Vec<Row>)> {
    let both = [false, true];
    both.into_iter()
        .flat_map(|link| both.map(|image| (link, image)))
        .flat_map(|(link, image)| both.map(|table| (link, image, table)))
        .map(|place| (place, text_menu(place.0, place.1, place.2)))
        .collect()
}

const ADDED_ENTRIES: [&str; 4] = [
    "app.about",
    "app.checkForUpdates",
    "view.footnotesOnPages.toggle",
    "editor.horizontalLine.insert",
];
const ADDED_SUBMENUS: [&str; 3] = ["Panel widths", "Split size", "Colour scheme"];

fn is_added(row: &Row) -> bool {
    match row {
        Row::Entry { command, .. } => ADDED_ENTRIES.contains(&command.as_str()),
        Row::Submenu(label, ..) => ADDED_SUBMENUS.contains(&label.as_str()),
        Row::Separator => false,
    }
}

#[test]
fn the_menu_bar_has_the_menus_labels_and_order_of_the_cpp_version_and_the_named_additions() {
    let reference = reference();
    let expected = reference["menus"].as_array().unwrap();
    assert_eq!(MENUS.len(), expected.len());
    for (menu, expected) in MENUS.iter().zip(expected) {
        assert_eq!(menu.title, expected["title"]);
        let (added, shown): (Vec<Row>, Vec<Row>) =
            rows(menu.rows(|_| true)).into_iter().partition(is_added);
        assert_eq!(shown, rows_of_cpp(&expected["items"]));
        let expected = match menu.title {
            "View" => 4,
            "Tools" => 2,
            "Insert" => 1,
            _ => 0,
        };
        assert_eq!(added.len(), expected, "{}", menu.title);
    }
}

#[test]
fn the_text_menu_shows_what_fits_the_place_in_the_order_of_the_cpp_version() {
    let reference = reference();
    let expected = reference["contextMenus"].as_array().unwrap();
    let menus = every_text_menu();
    assert_eq!(menus.len(), expected.len());
    for ((place, menu), expected) in menus.iter().zip(expected) {
        assert_eq!(
            [place.0, place.1, place.2].map(Value::from),
            [
                expected["onLink"].clone(),
                expected["onImage"].clone(),
                expected["inTable"].clone()
            ]
        );
        let commands: Vec<Option<&str>> = menu
            .iter()
            .map(|row| match row {
                Row::Entry { command, label, .. } => {
                    assert_eq!(label, Command::find(command).unwrap().title);
                    Some(command.as_str())
                }
                Row::Separator => None,
                Row::Submenu(..) => panic!("{row:?}"),
            })
            .collect();
        let expected: Vec<Option<&str>> = expected["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["command"].as_str())
            .collect();
        assert_eq!(commands, expected, "{place:?}");
    }
}

#[test]
fn the_editor_options_have_the_switches_of_the_cpp_version_and_stay_open() {
    let labels = |rows: Vec<Row>| {
        rows.into_iter()
            .map(|row| match row {
                Row::Entry { command, label, .. } => (command, label),
                other => panic!("{other:?}"),
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        labels(rows(EDITOR_OPTIONS.rows(|_| true))),
        labels(rows_of_cpp(&reference()["editorOptions"]))
    );
    let stay_open: Vec<_> = all_menus()
        .into_iter()
        .filter(|menu| menu.stays_open)
        .collect();
    assert_eq!(stay_open, [EDITOR_OPTIONS]);
    let entries = entries(EDITOR_OPTIONS.items);
    assert!(entries.iter().all(|entry| entry.is_switch));
    let needs: Vec<_> = entries
        .iter()
        .map(|entry| entry.needs_switched_on)
        .collect();
    let expected: [&[&str]; 5] = [
        &[],
        &["editor.vim.toggle"],
        &[],
        &["view.lineNumbers.toggle"],
        &["editor.vim.toggle", "view.lineNumbers.toggle"],
    ];
    assert_eq!(needs, expected);
}

#[test]
fn chapters_and_headings_have_their_own_small_menus() {
    assert_eq!(
        commands_in(&rows(CHAPTER_MENU.rows(|_| true))),
        ["workspace.renameChapter", "workspace.deleteChapter"]
    );
    assert_eq!(
        commands_in(&rows(OUTLINE_MENU.rows(|_| true))),
        ["editor.section.moveUp", "editor.section.moveDown"]
    );
}

#[test]
fn the_project_menu_lists_projects_before_ways_to_add_one() {
    assert_eq!(PROJECT_MENU.first(), Some(&ProjectEntry::RecentProjects));
    let labels: Vec<_> = project_entries()
        .iter()
        .map(|entry| (entry.command, entry.label()))
        .collect();
    assert_eq!(
        labels,
        [
            ("workspace.createProject", "Create project…"),
            ("workspace.openFolder", "Open folder…")
        ]
    );
    assert_eq!(PROJECT_MENU.len(), 3);
}

#[test]
fn the_settings_panel_resets_what_its_tab_shows() {
    let follow = || Row::Entry {
        command: "view.panelFollowsCursor.toggle".to_owned(),
        label: "Tabs follow the cursor".to_owned(),
        is_switch: true,
    };
    let reset = |command: &str, label: &str| {
        vec![
            Row::Entry {
                command: command.to_owned(),
                label: label.to_owned(),
                is_switch: false,
            },
            Row::Separator,
            follow(),
        ]
    };
    let shown = SETTINGS_TABS.map(|tab| rows(tab.menu().rows(|_| true)));
    assert_eq!(
        shown,
        [
            reset("view.pageSetup.reset", "Reset to defaults"),
            reset("editor.style.reset", "Reset the style"),
            vec![follow()]
        ]
    );
}

#[test]
fn every_entry_names_a_command_and_only_labels_that_differ_are_kept() {
    for entry in every_entry() {
        let command = Command::find(entry.command)
            .unwrap_or_else(|| panic!("{} does not exist", entry.command));
        assert_ne!(entry.own_label, Some(command.title), "{}", entry.command);
        for switch in entry.needs_switched_on {
            assert!(Command::find(switch).is_some(), "{switch}");
        }
    }
}

#[test]
fn every_command_is_in_a_menu_or_in_the_list_of_exceptions() {
    let in_menus: BTreeSet<_> = every_entry().iter().map(|entry| entry.command).collect();
    let missing: BTreeSet<_> = COMMANDS
        .iter()
        .map(|command| command.id)
        .filter(|id| !in_menus.contains(id))
        .collect();
    assert_eq!(missing, BTreeSet::from(IN_NO_MENU));
}

#[test]
fn no_command_appears_twice_in_one_menu() {
    let bar = MENUS.iter().map(|menu| rows(menu.rows(|_| true)));
    let text = every_text_menu().into_iter().map(|(_, menu)| menu);
    let others = [EDITOR_OPTIONS, CHAPTER_MENU, OUTLINE_MENU]
        .into_iter()
        .chain(SETTINGS_TABS.map(SettingsTab::menu))
        .map(|menu| rows(menu.rows(|_| true)));
    for menu in bar.chain(text).chain(others) {
        let commands = commands_in(&menu);
        let different: BTreeSet<_> = commands.iter().collect();
        assert_eq!(different.len(), commands.len(), "{commands:?}");
    }
}

#[test]
fn hidden_parts_leave_no_separator_at_an_edge_or_beside_another() {
    const PARTS: Menu = Menu {
        title: "",
        items: &[
            MenuItem::Part(Shown::When(Condition::OnLink), CHAPTER_MENU.items),
            MenuItem::Separator,
            MenuItem::Part(Shown::When(Condition::OnImage), OUTLINE_MENU.items),
            MenuItem::Separator,
            MenuItem::Part(Shown::Unless(Condition::InTable), CHAPTER_MENU.items),
        ],
        stays_open: false,
    };
    let count = |shown: &[Condition]| {
        let rows = PARTS.rows(|condition| shown.contains(&condition));
        let separators = rows
            .iter()
            .filter(|row| **row == MenuRow::Separator)
            .count();
        (rows.len(), separators)
    };
    assert_eq!(count(&[]), (2, 0));
    assert_eq!(count(&[Condition::OnLink]), (5, 1));
    assert_eq!(count(&[Condition::OnLink, Condition::OnImage]), (8, 2));
    assert_eq!(count(&[Condition::OnLink, Condition::InTable]), (2, 0));
    assert_eq!(count(&[Condition::InTable]), (0, 0));
}
