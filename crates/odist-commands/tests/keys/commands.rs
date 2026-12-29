use odist_commands::{
    COMMANDS, Command, EXPLANATIONS, LEADER_GROUPS, Shortcut, System, belongs_to_project,
};
use std::collections::{BTreeMap, BTreeSet};

const SHARED_SHORTCUTS: [(&str, &[&str]); 3] = [
    (
        "Alt+Enter",
        &[
            "editor.link.open",
            "editor.contents.open",
            "editor.list.check",
        ],
    ),
    (
        "Alt+Shift+Up",
        &[
            "editor.table.moveRowUp",
            "editor.paragraph.moveUp",
            "editor.section.moveUp",
        ],
    ),
    (
        "Alt+Shift+Down",
        &[
            "editor.table.moveRowDown",
            "editor.paragraph.moveDown",
            "editor.section.moveDown",
        ],
    ),
];

fn shortcuts_of(command: &Command) -> BTreeSet<Shortcut> {
    command
        .shortcuts
        .iter()
        .map(|text| text.parse().unwrap())
        .collect()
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
fn every_command_has_an_id_a_title_and_a_leader_sequence_of_its_own() {
    for part in [
        |command: &Command| command.id,
        |command: &Command| command.title,
        |command: &Command| command.leader,
    ] {
        let different: BTreeSet<&str> = COMMANDS.iter().map(part).collect();
        assert_eq!(different.len(), COMMANDS.len());
        assert!(!different.contains(""));
    }
}

#[test]
fn the_shortcuts_people_know_from_other_programs_work() {
    for (shortcut, id) in [
        ("Ctrl+C", "editor.copy"),
        ("Ctrl+X", "editor.cut"),
        ("Ctrl+Z", "editor.undo"),
        ("Ctrl+Y", "editor.redo"),
        ("Ctrl+Shift+Z", "editor.redo"),
        ("Ctrl+A", "editor.selectAll"),
        ("Ctrl+S", "document.checkpoint"),
        ("Ctrl+F", "editor.find"),
        ("Ctrl+B", "editor.format.bold"),
        ("Ctrl+I", "editor.format.italic"),
        ("Ctrl+U", "editor.format.underline"),
        ("Ctrl+Q", "app.quit"),
    ] {
        let shortcuts = Command::find(id)
            .unwrap()
            .default_shortcuts_on(System::Other);
        assert!(shortcuts.contains(&shortcut.parse().unwrap()), "{id}");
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
        .map(|(shortcut, users)| (shortcut.parse().unwrap(), users.to_vec()))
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
    assert!(belongs_to_project(
        "editor.extensionBlock.apply.odist.stat-blocks/stat-block"
    ));
    assert!(belongs_to_project("extension.odist.goals.show"));
    assert!(!belongs_to_project("editor.style.apply."));
    assert!(!belongs_to_project("editor.table.insert"));
}

#[test]
fn names_of_commands_are_short_and_differ_from_each_other() {
    const LONGEST: usize = 28;
    let mut names = BTreeSet::new();
    for command in COMMANDS {
        let length = command.title.chars().count();
        assert!(length <= LONGEST, "{}: {length}", command.title);
        assert!(
            names.insert((command.category.title(), command.title)),
            "{}",
            command.title
        );
    }
}

#[test]
fn explanations_belong_to_commands_and_are_one_sentence() {
    for (id, words) in EXPLANATIONS {
        let command = Command::find(id).unwrap_or_else(|| panic!("{id}"));
        assert_eq!(command.explanation(), Some(words));
        assert!(
            words.ends_with('.') && words.matches(". ").count() == 0,
            "{words}"
        );
    }
}
