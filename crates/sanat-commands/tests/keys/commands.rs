use sanat_commands::{COMMANDS, Command, LEADER_GROUPS, Shortcut, System, belongs_to_project};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const DEFAULTS_OF_CPP: &str = include_str!("reference/keymap-defaults.json");
const SHARED_SHORTCUTS: [(&str, &str, &str); 3] = [
    ("Alt+Enter", "editor.link.open", "editor.list.check"),
    (
        "Alt+Shift+Up",
        "editor.table.moveRowUp",
        "editor.section.moveUp",
    ),
    (
        "Alt+Shift+Down",
        "editor.table.moveRowDown",
        "editor.section.moveDown",
    ),
];
const WITHOUT_LEADER_KEY_IN_CPP: usize = 76;
const ADDED_TO_THE_CPP_LIST: [(&str, &str); 22] = [
    ("app.about", "About Sanat"),
    ("app.checkForUpdates", "Check for updates…"),
    ("editor.style.reset", "Reset the style to its defaults"),
    (
        "view.footnotesOnPages.toggle",
        "Footnotes at the bottom of the page",
    ),
    (
        "view.pageSetup.reset",
        "Reset the page setup to its defaults",
    ),
    ("view.palette.sanat", "Colour scheme: Sanat"),
    ("view.palette.nord", "Colour scheme: Nord"),
    ("view.palette.solarized", "Colour scheme: Solarized"),
    ("view.palette.gruvbox", "Colour scheme: Gruvbox"),
    ("view.palette.rosepine", "Colour scheme: Rosé Pine"),
    ("view.sidebar.wider", "Make the chapters sidebar wider"),
    (
        "view.sidebar.narrower",
        "Make the chapters sidebar narrower",
    ),
    ("view.pageSetup.wider", "Make the settings panel wider"),
    (
        "view.pageSetup.narrower",
        "Make the settings panel narrower",
    ),
    (
        "view.panels.resetWidths",
        "Reset the widths of the sidebar and the settings panel",
    ),
    ("view.split.wider", "Make the split wider"),
    ("view.split.narrower", "Make the split narrower"),
    ("view.split.taller", "Make the split taller"),
    ("view.split.shorter", "Make the split shorter"),
    ("editor.horizontalLine.insert", "Horizontal line"),
    ("workspace.createProject", "Create project…"),
    ("workspace.openFolder", "Open a folder as a project…"),
];

fn cpp_defaults() -> Value {
    serde_json::from_str(DEFAULTS_OF_CPP).unwrap()
}

fn shortcuts_of(command: &Command) -> BTreeSet<Shortcut> {
    command
        .shortcuts
        .iter()
        .map(|text| text.parse().unwrap())
        .collect()
}

fn is_added(command: &Command) -> bool {
    ADDED_TO_THE_CPP_LIST
        .iter()
        .any(|(id, _)| *id == command.id)
}

fn commands_by_shortcut() -> BTreeMap<Shortcut, Vec<&'static str>> {
    let mut users: BTreeMap<Shortcut, Vec<&str>> = BTreeMap::new();
    for command in COMMANDS {
        for shortcut in shortcuts_of(command) {
            users.entry(shortcut).or_default().push(command.id);
        }
    }
    users
}

#[test]
fn the_list_has_the_commands_and_titles_of_the_cpp_version_and_the_named_additions() {
    let reference = cpp_defaults();
    let mut expected: BTreeMap<&str, &str> = reference["commands"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(id, title)| (id.as_str(), title.as_str().unwrap()))
        .collect();
    for (id, title) in ADDED_TO_THE_CPP_LIST {
        assert_eq!(expected.insert(id, title), None, "{id}");
    }
    let listed: BTreeMap<&str, &str> = COMMANDS
        .iter()
        .map(|command| (command.id, command.title))
        .collect();
    assert_eq!(listed, expected);
    assert_eq!(listed.len(), COMMANDS.len());
}

#[test]
fn the_default_shortcuts_are_those_of_the_cpp_version() {
    let reference = cpp_defaults();
    for command in COMMANDS {
        if is_added(command) {
            assert!(command.shortcuts.is_empty(), "{}", command.id);
            continue;
        }
        let mut expected: BTreeSet<Shortcut> = reference["shortcuts"][command.id]
            .as_array()
            .unwrap()
            .iter()
            .map(|text| text.as_str().unwrap().parse().unwrap())
            .collect();
        for (shortcut, specific, general) in SHARED_SHORTCUTS {
            if [specific, general].contains(&command.id) {
                expected.insert(shortcut.parse().unwrap());
            }
        }
        let shortcuts = command.default_shortcuts_on(System::Other);
        let shortcuts: BTreeSet<Shortcut> = shortcuts.into_iter().collect();
        assert_eq!(shortcuts, expected, "{}", command.id);
    }
}

#[test]
fn shortcuts_are_shared_only_where_the_first_command_is_the_more_specific_one() {
    let shared: BTreeMap<Shortcut, Vec<&str>> = commands_by_shortcut()
        .into_iter()
        .filter(|(_, users)| users.len() > 1)
        .collect();
    let expected = SHARED_SHORTCUTS
        .iter()
        .map(|(shortcut, specific, general)| (shortcut.parse().unwrap(), vec![*specific, *general]))
        .collect();
    assert_eq!(shared, expected);
}

#[test]
fn no_default_shortcut_takes_a_key_away_from_typing_or_begins_another() {
    let shortcuts: Vec<Shortcut> = commands_by_shortcut().into_keys().collect();
    for shortcut in &shortcuts {
        assert!(!shortcut.strokes()[0].replaces_typing(), "{shortcut}");
        assert!(
            !shortcuts.iter().any(|other| {
                other != shortcut && other.strokes().starts_with(shortcut.strokes())
            })
        );
    }
}

#[test]
fn leader_sequences_of_the_cpp_version_are_unchanged_and_every_command_has_one() {
    let reference = cpp_defaults();
    let expected = reference["leaderKeys"].as_object().unwrap();
    for (sequence, id) in expected {
        let command = Command::find(id.as_str().unwrap()).unwrap();
        assert_eq!(command.leader, sequence, "{}", command.id);
    }
    assert!(COMMANDS.iter().all(|command| !command.leader.is_empty()));
    assert_eq!(
        COMMANDS.len() - expected.len(),
        WITHOUT_LEADER_KEY_IN_CPP + ADDED_TO_THE_CPP_LIST.len()
    );
}

#[test]
fn no_leader_sequence_is_the_beginning_of_another() {
    for command in COMMANDS {
        let hidden: Vec<&str> = COMMANDS
            .iter()
            .filter(|other| other.id != command.id && other.leader.starts_with(command.leader))
            .map(|other| other.id)
            .collect();
        assert_eq!(hidden, [""; 0], "hidden by {}", command.id);
    }
}

#[test]
fn leader_groups_start_with_their_key_and_have_commands() {
    let mut sequences = BTreeSet::new();
    for group in LEADER_GROUPS {
        assert_eq!(group.label.chars().next(), group.sequence.chars().last());
        assert!(sequences.insert(group.sequence), "{}", group.sequence);
        assert!(COMMANDS.iter().any(|command| {
            command.leader.len() > group.sequence.len()
                && command.leader.starts_with(group.sequence)
        }));
    }
}

#[test]
fn every_group_but_that_of_links_has_a_name() {
    let mut unnamed = BTreeSet::new();
    for command in COMMANDS {
        for (end, _) in command.leader.char_indices().skip(1) {
            let prefix = &command.leader[..end];
            if !LEADER_GROUPS.iter().any(|group| group.sequence == prefix) {
                unnamed.insert(prefix);
            }
        }
    }
    assert_eq!(unnamed, BTreeSet::from(["k"]));
}

#[test]
fn commands_of_own_styles_belong_to_the_project() {
    assert!(belongs_to_project("editor.style.apply.0193-a"));
    assert!(belongs_to_project("editor.callout.apply.0193-a"));
    assert!(!belongs_to_project("editor.style.apply."));
    assert!(!belongs_to_project("editor.table.insert"));
}
