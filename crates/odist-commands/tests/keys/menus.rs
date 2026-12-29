use odist_commands::{
    CHAPTER_MENU, COMMANDS, Command, Condition, EDITOR_OPTIONS, MENUS, Menu, MenuEntry, MenuItem,
    MenuRow, OUTLINE_MENU, PROJECT_MENU, ProjectEntry, SettingsTab, Shown, TEXT_MENU,
};
use std::collections::BTreeSet;

const SETTINGS_TABS: [SettingsTab; 10] = SettingsTab::ALL;

const IN_NO_MENU: [&str; 72] = [
    "app.keyBindings.file",
    "app.extensions.review",
    "app.extensions.revisions",
    "app.extensions.tags",
    "app.extensions.ttrpg",
    "app.extensions.vim",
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

fn rows(shown: Vec<MenuRow>) -> Vec<Row> {
    rows_when(shown, &|_| true)
}

fn rows_when(shown: Vec<MenuRow>, holds: &dyn Fn(Condition) -> bool) -> Vec<Row> {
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
                let inside = rows_when(submenu.rows(holds), holds);
                Row::Submenu(submenu.label.to_owned(), inside)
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
        Condition::HasReview
        | Condition::HasRevisions
        | Condition::OnContents
        | Condition::OnUnknownWord => false,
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

#[test]
fn the_menu_bar_has_its_menus_in_the_usual_order() {
    let titles: Vec<_> = MENUS.iter().map(|menu| menu.title).collect();
    assert_eq!(
        titles,
        [
            "Odist", "File", "Edit", "View", "Insert", "Format", "Table", "Tools", "Help"
        ]
    );
}

#[test]
fn no_menu_of_the_bar_is_long_and_no_submenu_has_another() {
    fn check(name: &str, rows: &[Row], depth: usize) {
        let is_row = |row: &&Row| **row != Row::Separator;
        let length = rows.iter().filter(is_row).count();
        assert!(length <= 18, "{name} has {length} rows");
        assert!(depth <= 2, "{name} is too deep");
        for row in rows {
            if let Row::Submenu(label, rows) = row {
                assert!(rows.len() > 1, "{label} has one row only");
                check(label, rows, depth + 1);
            }
        }
    }
    for menu in MENUS {
        check(menu.title, &rows(menu.rows(|_| true)), 1);
    }
}

#[test]
fn the_text_menu_adds_what_fits_the_place() {
    let commands = |link, image, table| -> BTreeSet<String> {
        let menu = text_menu(link, image, table);
        commands_in(&menu).into_iter().map(str::to_owned).collect()
    };
    let anywhere = commands(false, false, false);
    assert!(anywhere.contains("editor.copy"));
    for (place, start) in [
        (commands(true, false, false), "editor.link."),
        (commands(false, true, false), "editor.image."),
        (commands(false, false, true), "editor.table."),
    ] {
        let more: Vec<_> = place.difference(&anywhere).collect();
        assert!(!more.is_empty(), "{start}");
        assert!(more.iter().all(|id| id.starts_with(start)), "{more:?}");
    }
}

#[test]
fn no_menu_starts_or_ends_with_a_separator_or_has_two_in_a_row() {
    let bar = MENUS.iter().map(|menu| rows(menu.rows(|_| true)));
    let text = every_text_menu().into_iter().map(|(_, menu)| menu);
    for menu in bar.chain(text) {
        let is_separator = |row: Option<&Row>| row == Some(&Row::Separator);
        assert!(!is_separator(menu.first()) && !is_separator(menu.last()));
        assert!(!menu.windows(2).any(|pair| pair[0] == pair[1]), "{menu:?}");
    }
}

#[test]
fn the_editor_options_are_switches_and_stay_open() {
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
    let expected: [&[&str]; 6] = [
        &[],
        &[],
        &[],
        &[],
        &["view.lineNumbers.toggle"],
        &["view.lineNumbers.toggle"],
    ];
    assert_eq!(needs, expected);
}

#[test]
fn what_belongs_to_vim_is_offered_only_while_it_is_on() {
    let tools = MENUS.iter().find(|menu| menu.title == "Tools").unwrap();
    for menu in [*tools, EDITOR_OPTIONS] {
        let offered = |has_vim| {
            let holds = |condition| has_vim && condition == Condition::HasVim;
            rows(menu.rows(holds))
        };
        for command in [
            "view.whichKey.toggle",
            "view.relativeLineNumbers.toggle",
            "view.vimDisplayLines.toggle",
        ] {
            assert!(commands_in(&offered(true)).contains(&command), "{command}");
            assert!(
                !commands_in(&offered(false)).contains(&command),
                "{command}"
            );
        }
    }
    let without = rows(tools.rows(|_| false));
    assert_eq!(
        commands_in(&without),
        [
            "editor.vim.toggle",
            "workspace.language",
            "editor.language.chapter",
            "editor.language.text",
            "editor.markdownShortcuts.toggle",
            "editor.spelling.suggest",
            "editor.spelling.addToProject",
            "editor.spelling.addToPersonal",
            "editor.spelling.list",
            "editor.spelling.words"
        ]
    );
}

#[test]
fn chapters_and_headings_have_their_own_small_menus() {
    assert_eq!(
        commands_in(&rows(CHAPTER_MENU.rows(|_| true))),
        [
            "workspace.renameChapter",
            "workspace.duplicateChapter",
            "workspace.moveChapterUp",
            "workspace.moveChapterDown",
            "workspace.deleteChapter"
        ]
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
            ("workspace.openProjectFile", "Open project file…"),
            ("workspace.openFolder", "Open folder…"),
            ("workspace.importProject", "New project from files…"),
            ("workspace.importVault", "Import Obsidian vault…")
        ]
    );
    assert_eq!(PROJECT_MENU.len(), 6);
}

#[test]
fn the_settings_panel_resets_what_its_tab_shows() {
    let follow = || Row::Entry {
        command: "view.panelFollowsCursor.toggle".to_owned(),
        label: "Settings follow cursor".to_owned(),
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
    let shown = SETTINGS_TABS.into_iter().filter(|tab| !tab.is_list());
    let shown: Vec<_> = shown.map(|tab| rows(tab.menu().rows(|_| true))).collect();
    assert_eq!(
        shown,
        [
            reset("view.pageSetup.reset", "Reset to defaults"),
            reset("editor.style.reset", "Reset style"),
            vec![follow()],
            vec![follow()],
            reset("editor.callout.styles", "Edit box styles…"),
            vec![follow()],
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
fn revisions_are_offered_only_while_their_extension_is_on() {
    let edit = MENUS.iter().find(|menu| menu.title == "Edit").unwrap();
    for menu in [*edit, TEXT_MENU] {
        let offers = |is_on: bool| {
            let shown = rows(menu.rows(|condition| condition == Condition::HasRevisions && is_on));
            let commands = commands_in(&shown);
            ["editor.revision.create", "editor.revision.show"]
                .iter()
                .all(|id| commands.contains(id))
        };
        assert!(offers(true) && !offers(false));
    }
}

#[test]
fn comments_are_offered_only_while_the_extension_review_is_on() {
    let titled = |title: &str| *MENUS.iter().find(|menu| menu.title == title).unwrap();
    let commented = [
        (titled("Edit"), "editor.comment.next"),
        (titled("View"), "view.comments.toggle"),
        (TEXT_MENU, "editor.comment.answer"),
    ];
    for (menu, command) in commented {
        let offers = |is_on: bool| {
            let holds = |condition| match condition {
                Condition::HasReview => is_on,
                _ => condition == Condition::OnComment,
            };
            let shown = rows_when(menu.rows(holds), &holds);
            commands_in(&shown).contains(&command)
        };
        assert!(offers(true) && !offers(false), "{command}");
    }
}

#[test]
fn a_revision_from_a_comment_needs_both_extensions() {
    let edit = MENUS.iter().find(|menu| menu.title == "Edit").unwrap();
    for menu in [*edit, TEXT_MENU] {
        let offers = |on: &[Condition]| {
            let met = |condition| condition == Condition::OnComment || on.contains(&condition);
            let shown = menu.rows(met).into_iter().flat_map(|row| match row {
                MenuRow::Submenu(submenu) => submenu.rows(met),
                row => vec![row],
            });
            commands_in(&rows(shown.collect())).contains(&"editor.comment.revise")
        };
        assert!(offers(&[Condition::HasReview, Condition::HasRevisions]));
        assert!(!offers(&[Condition::HasReview]) && !offers(&[Condition::HasRevisions]));
    }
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
    let (chapter, outline) = (CHAPTER_MENU.items.len(), OUTLINE_MENU.items.len());
    assert_eq!(count(&[]), (chapter, 0));
    assert_eq!(count(&[Condition::OnLink]), (2 * chapter + 1, 1));
    assert_eq!(
        count(&[Condition::OnLink, Condition::OnImage]),
        (2 * chapter + outline + 2, 2)
    );
    assert_eq!(
        count(&[Condition::OnLink, Condition::InTable]),
        (chapter, 0)
    );
    assert_eq!(count(&[Condition::InTable]), (0, 0));
}

#[test]
fn the_view_menu_has_line_numbers_and_paragraph_bars_without_vim() {
    let view = MENUS.iter().find(|menu| menu.title == "View").unwrap();
    let offered = rows(view.rows(|_| false));
    let offered = commands_in(&offered);
    for command in ["view.lineNumbers.toggle", "view.paragraphBars.toggle"] {
        assert!(offered.contains(&command), "{command}");
    }
}

#[test]
fn the_text_menu_stays_short_in_a_table() {
    let is_row = |row: &&Row| **row != Row::Separator;
    let menu = text_menu(false, false, true);
    assert!(menu.iter().filter(is_row).count() <= 14, "{menu:?}");
}

#[test]
fn tables_have_a_menu_of_their_own_in_the_bar() {
    let titled = |title: &str| *MENUS.iter().find(|menu| menu.title == title).unwrap();
    let format = rows(titled("Format").rows(|_| true));
    assert!(
        commands_in(&format)
            .iter()
            .all(|id| !id.starts_with("editor.table."))
    );
    let table = rows(titled("Table").rows(|_| true));
    assert!(
        commands_in(&table)
            .iter()
            .all(|id| id.starts_with("editor.table."))
    );
}

#[test]
fn help_leads_to_the_keys_the_sample_and_the_website() {
    let help = MENUS.last().unwrap();
    assert_eq!(help.title, "Help");
    let help = rows(help.rows(|_| true));
    let help = commands_in(&help);
    for command in ["app.keyBindings", "workspace.openSample", "app.website"] {
        assert!(help.contains(&command), "{command}");
    }
}
