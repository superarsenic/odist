use odist_commands::{
    COMMANDS, Keymap, KeymapError, KeymapFile, MAX_STROKES, Shortcut, defaults_as_file,
};
use proptest::prelude::*;
use serde_json::{Value, json};

const BOLD: &str = "editor.format.bold";
const ITALIC: &str = "editor.format.italic";

fn keymap_and_mistakes(text: &str) -> (Keymap, Vec<String>) {
    let (keymap, mistakes) = KeymapFile::read(text).unwrap().keymap(&[]);
    (keymap, mistakes.iter().map(ToString::to_string).collect())
}

fn shortcuts(keymap: &Keymap, command: &str) -> Vec<String> {
    keymap
        .shortcuts(command)
        .iter()
        .map(ToString::to_string)
        .collect()
}

fn here(text: &str) -> String {
    shortcut(text).to_string()
}

fn shortcut(text: &str) -> Shortcut {
    text.parse().unwrap()
}

fn written(file: &KeymapFile) -> Value {
    serde_json::from_str(&file.write()).unwrap()
}

#[test]
fn an_empty_or_new_file_changes_nothing() {
    for text in [
        "",
        " \n",
        "{}",
        "\u{FEFF}{}",
        &KeymapFile::default().write(),
    ] {
        assert_eq!(
            keymap_and_mistakes(text),
            (Keymap::default(), vec![]),
            "{text}"
        );
    }
}

#[test]
fn only_what_is_written_differs_from_the_defaults() {
    let (keymap, mistakes) = keymap_and_mistakes(
        r#"{"leader": ",", "note": "mine",
            "shortcuts": {"editor.format.italic": "Mod+B", "editor.undo": [], "editor.redo": ""},
            "leaderKeys": {"x": "editor.format.italic", "fb": ""}}"#,
    );
    assert_eq!(mistakes, [""; 0]);
    assert_eq!(shortcuts(&keymap, ITALIC), [here("Mod+B")]);
    assert_eq!(shortcuts(&keymap, BOLD), [""; 0]);
    assert_eq!(shortcuts(&keymap, "editor.undo"), [""; 0]);
    assert_eq!(shortcuts(&keymap, "editor.redo"), [""; 0]);
    assert_eq!(
        shortcuts(&keymap, "editor.format.underline"),
        [here("Mod+U")]
    );
    assert_eq!(keymap.keys_of(ITALIC, true), here("Mod+B") + " · , x");
    assert_eq!(keymap.leader.keys_of(BOLD), None);
}

#[test]
fn a_file_that_cannot_be_read_names_the_line() {
    let error = |text: &str| KeymapFile::read(text).unwrap_err().to_string();
    assert!(error("{\n \"shortcuts\": {\n oops").starts_with("line 3: "));
    assert_eq!(error("[]"), "line 1: it must start with {");
    let large = " ".repeat((1 << 20) + 1);
    assert_eq!(KeymapFile::read(&large), Err(KeymapError::TooLarge));
    assert!(KeymapFile::read(&"[".repeat(100_000)).is_err());
}

#[test]
fn a_wrong_entry_is_named_with_its_line_and_the_rest_applies() {
    let (keymap, mistakes) = keymap_and_mistakes(
        r#"{
  "shortcuts": {
    "editor.format.bold": ["Ctrl+Nonsense"],
    "editor.format.italic": ["Hyper+I", "Mod+Alt+Shift+I"],
    "no.such": "F9",
    "editor.format.underline": 7,
    "editor.undo": "z",
    "editor.redo": "F9"
  },
  "leaderKeys": {
    "x": "no.such.either",
    "much too long": "editor.undo",
    "y": null,
    "z": "editor.redo"
  },
  "leader": "ab"
}"#,
    );
    assert_eq!(
        mistakes,
        [
            "line 3, editor.format.bold: “Ctrl+Nonsense” is not a key",
            "line 4, editor.format.italic: “Hyper+I” is not a key",
            "line 5, no.such: there is no command “no.such”",
            "line 6, editor.format.underline: this must be a text in quotation marks",
            "line 7, editor.undo: “z” is needed for typing; add Ctrl or Alt",
            "line 11, x: there is no command “no.such.either”",
            "line 12, m u c h Space t o o Space l o n g: a leader sequence has 1 to 8 keys",
            "line 13, y: this must be a text in quotation marks",
            "line 16, leader: the leader “ab” must be a single key",
        ]
    );
    assert_eq!(shortcuts(&keymap, BOLD), [here("Mod+B")]);
    assert_eq!(shortcuts(&keymap, ITALIC), [here("Mod+Alt+Shift+I")]);
    assert_eq!(shortcuts(&keymap, "editor.redo"), ["F9"]);
    assert_eq!(
        keymap.leader.keys_of("editor.redo").as_deref(),
        Some("Space r")
    );
    assert_eq!(keymap.leader.bindings()["z"], "editor.redo");
}

#[test]
fn a_command_named_like_an_entry_does_not_change_its_line() {
    let (_, mistakes) = keymap_and_mistakes("{\"leaderKeys\": {\"y\": 5,\n\"x\": \"y\"}}");
    assert_eq!(
        mistakes,
        [
            "line 1, y: this must be a text in quotation marks",
            "line 2, x: there is no command “y”",
        ]
    );
}

#[test]
fn groups_of_the_wrong_kind_are_named() {
    let (keymap, mistakes) = keymap_and_mistakes(
        "{\"shortcuts\": [\"leaderKeys\"],\n\"leaderKeys\": 1,\n\"leader\": 2}",
    );
    assert_eq!(
        mistakes,
        [
            "line 1, shortcuts: this must be a group of entries in { }",
            "line 2, leaderKeys: this must be a group of entries in { }",
            "line 3, leader: this must be a text in quotation marks",
        ]
    );
    assert_eq!(keymap, Keymap::default());
}

#[test]
fn a_key_given_twice_belongs_to_the_last_command() {
    let (keymap, mistakes) = keymap_and_mistakes(
        r#"{"shortcuts": {"editor.undo": ["F9", "F9"],
"editor.redo": "F9"}}"#,
    );
    assert_eq!(
        mistakes,
        [
            "line 2, editor.redo: “F9” was given to editor.undo before; it now belongs to this command"
        ]
    );
    assert_eq!(shortcuts(&keymap, "editor.redo"), ["F9"]);
    assert_eq!(shortcuts(&keymap, "editor.undo"), [""; 0]);
}

#[test]
fn leader_keys_that_hide_others_are_named() {
    let (_, mistakes) = keymap_and_mistakes(
        r#"{"leaderKeys": {
"c": "editor.undo",
"wq": "app.quit",
"é": "editor.undo",
"ä": "",
"f": ""}}"#,
    );
    assert_eq!(
        mistakes,
        [
            "line 2, c: this hides the longer sequences that begin with it",
            "line 3, w q: this can't be reached, because “w” already runs a command",
        ]
    );
}

#[test]
fn a_command_has_a_limited_number_of_shortcuts() {
    let many: Vec<String> = (1..=17).map(|n| format!("F{n}")).collect();
    let text = json!({"shortcuts": {BOLD: many}}).to_string();
    let (keymap, mistakes) = keymap_and_mistakes(&text);
    assert_eq!(keymap, Keymap::default());
    assert!(mistakes[0].ends_with("a command can have 16 shortcuts at most"));
}

#[test]
fn keys_of_own_styles_wait_until_their_project_is_open() {
    let own = "editor.style.apply.0193-a";
    let text = json!({"shortcuts": {own: "Mod+B"}, "leaderKeys": {"sx": own}}).to_string();
    let file = KeymapFile::read(&text).unwrap();
    assert_eq!(file.keymap(&[]), (Keymap::default(), vec![]));
    let (keymap, mistakes) = file.keymap(&[own]);
    assert!(mistakes.is_empty());
    assert_eq!(keymap.keys_of(own, true), here("Mod+B") + " · Space s x");
    assert_eq!(shortcuts(&keymap, BOLD), [""; 0]);
}

#[test]
fn changes_are_written_without_losing_what_is_not_understood() {
    let mut file = KeymapFile::read(
        r#"{"note": {"by": ["me", 1.50]}, "shortcuts": {"no.such": "F9", "editor.undo": "Ctrl+Nonsense"},
            "leaderKeys": {"x": 5}}"#,
    )
    .unwrap();
    file.set_shortcuts(BOLD, &[shortcut("Mod+Alt+B")]).unwrap();
    file.bind_leader("y", BOLD).unwrap();
    file.set_leader(Some(','));
    assert_eq!(
        written(&file),
        json!({
            "note": {"by": ["me", 1.5]},
            "shortcuts": {"no.such": "F9", "editor.undo": "Ctrl+Nonsense", BOLD: [here("Mod+Alt+B")]},
            "leaderKeys": {"x": 5, "y": BOLD},
            "leader": ","
        })
    );
    let names: Vec<String> = written(&file)
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    assert_eq!(names, ["note", "shortcuts", "leaderKeys", "leader"]);
}

#[test]
fn what_equals_the_defaults_is_not_written() {
    let mut file = KeymapFile::default();
    file.set_shortcuts(BOLD, &[]).unwrap();
    file.bind_leader("fb", "").unwrap();
    file.bind_leader("qq", BOLD).unwrap();
    assert_eq!(
        written(&file),
        json!({"leader": "Space", "shortcuts": {BOLD: []}, "leaderKeys": {"fb": "", "qq": BOLD}})
    );
    file.set_shortcuts(BOLD, &[shortcut("Mod+B")]).unwrap();
    file.bind_leader("fb", BOLD).unwrap();
    file.bind_leader("qq", "").unwrap();
    assert_eq!(file, KeymapFile::default());
    file.bind_leader("qq", BOLD).unwrap();
    file.reset_leader_keys();
    assert_eq!(file, KeymapFile::default());
}

#[test]
fn a_shortcut_taken_from_another_command_stays_taken() {
    let mut file = KeymapFile::default();
    let keys = [shortcut("Mod+Alt+X")];
    file.set_shortcuts(ITALIC, &[]).unwrap();
    file.set_shortcuts(BOLD, &keys).unwrap();
    file.set_shortcuts(ITALIC, &keys).unwrap();
    let (keymap, mistakes) = file.keymap(&[]);
    assert_eq!(mistakes, []);
    assert_eq!(shortcuts(&keymap, ITALIC), [here("Mod+Alt+X")]);
    assert_eq!(shortcuts(&keymap, BOLD), [""; 0]);

    file.set_shortcuts(ITALIC, &[shortcut("Mod+B")]).unwrap();
    file.reset_shortcuts(BOLD).unwrap();
    let (keymap, _) = file.keymap(&[]);
    assert_eq!(shortcuts(&keymap, BOLD), [here("Mod+B")]);
    assert_eq!(shortcuts(&keymap, ITALIC), [""; 0]);
}

#[test]
fn a_shortcut_written_without_a_list_can_be_taken_too() {
    let mut file = KeymapFile::read(r#"{"shortcuts": {"editor.undo": "F9"}}"#).unwrap();
    file.set_shortcuts(BOLD, &[shortcut("F9")]).unwrap();
    assert_eq!(
        written(&file),
        json!({"shortcuts": {"editor.undo": [], BOLD: ["F9"]}})
    );
}

#[test]
fn what_cannot_be_stored_is_refused() {
    let mut file = KeymapFile::read(r#"{"shortcuts": 1, "leaderKeys": 1}"#).unwrap();
    assert!(file.set_shortcuts(BOLD, &[]).is_err());
    assert!(file.bind_leader("x", BOLD).is_err());
    assert_eq!(written(&file), json!({"shortcuts": 1, "leaderKeys": 1}));
    assert!(KeymapFile::default().bind_leader("", BOLD).is_err());
    assert!(KeymapFile::default().bind_leader("\n", BOLD).is_err());
}

#[test]
fn the_leader_can_be_any_key_or_none() {
    for key in [None, Some(' '), Some('é'), Some('\\')] {
        let mut file = KeymapFile::default();
        file.set_leader(key);
        let (keymap, mistakes) = KeymapFile::read(&file.write()).unwrap().keymap(&[]);
        assert_eq!((keymap.leader.key, mistakes), (key, vec![]));
    }
}

#[test]
fn the_file_of_defaults_names_every_command_and_changes_nothing() {
    let text = defaults_as_file();
    let content: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        content["commands"].as_object().unwrap().len(),
        COMMANDS.len()
    );
    assert_eq!(content["commands"][BOLD], "Bold");
    assert_eq!(content["shortcuts"][BOLD], json!([here("Mod+B")]));
    assert_eq!(content["leaderKeys"]["fb"], BOLD);
    let (keymap, mistakes) = KeymapFile::read(&text).unwrap().keymap(&[]);
    assert_eq!((keymap, mistakes), (Keymap::default(), vec![]));
}

fn name() -> impl Strategy<Value = String> {
    prop_oneof![
        Just(BOLD.to_owned()),
        Just(ITALIC.to_owned()),
        Just("leader".to_owned()),
        Just("shortcuts".to_owned()),
        Just("leaderKeys".to_owned()),
        Just("Ctrl+B".to_owned()),
        "[\"\\\\{}:,\\n a-z]{0,4}",
        "\\PC{0,10}",
    ]
}

fn value() -> impl Strategy<Value = Value> {
    let simple = prop_oneof![
        Just(Value::Null),
        any::<i32>().prop_map(Value::from),
        name().prop_map(Value::from)
    ];
    simple.prop_recursive(4, 24, 5, |inner| {
        prop_oneof![
            proptest::collection::vec(inner.clone(), 0..5).prop_map(Value::from),
            proptest::collection::vec((name(), inner), 0..5)
                .prop_map(|entries| Value::Object(entries.into_iter().collect())),
        ]
    })
}

proptest! {
    #[test]
    fn any_json_is_read_and_written_unchanged(value in value()) {
        let text = format!("{value:#}");
        if let Ok(mut file) = KeymapFile::read(&text) {
            prop_assert_eq!(written(&file), value);
            let lines = text.lines().count();
            let (_, mistakes) = file.keymap(&[]);
            prop_assert!(mistakes.iter().all(|mistake| (1..=lines).contains(&mistake.line)));
            let _ = file.set_shortcuts(BOLD, &[shortcut("Mod+B")]);
            let _ = file.bind_leader("x", BOLD);
            prop_assert!(KeymapFile::read(&file.write()).is_ok());
        }
    }

    #[test]
    fn mistakes_name_the_line_of_their_entry(before in 0usize..5, name in "[\"\\\\{}:,a-z]{1,6}") {
        let quoted = Value::from(name.as_str()).to_string();
        let text = format!("{{\"note\": \"{{\\\"\",\n\"shortcuts\": {{{}{quoted}: \"F9\"}}}}", "\n".repeat(before));
        let (_, mistakes) = KeymapFile::read(&text).unwrap().keymap(&[]);
        prop_assert_eq!(mistakes[0].line, before + 2);
        prop_assert_eq!(&mistakes[0].entry, &name);
    }

    #[test]
    fn damaged_files_are_read_or_refused(cut in 0usize..4000, insert in "\\PC{0,3}", at in 0usize..4000) {
        let text: Vec<char> = defaults_as_file().chars().take(cut).collect();
        let at = at.min(text.len());
        let damaged: String = text[..at].iter().copied().chain(insert.chars()).chain(text[at..].iter().copied()).collect();
        if let Ok(file) = KeymapFile::read(&damaged) {
            let _ = file.keymap(&[]);
        }
    }
}

#[test]
fn the_longest_shortcut_can_be_written() {
    let keys = ["Ctrl+K"; MAX_STROKES].join(" ");
    let mut file = KeymapFile::default();
    file.set_shortcuts(BOLD, &[shortcut(&keys)]).unwrap();
    assert_eq!(shortcuts(&file.keymap(&[]).0, BOLD), [keys]);
}

#[test]
fn leader_keys_of_one_command_are_changed_and_reset() {
    let mut file = KeymapFile::default();
    file.set_leader_keys(BOLD, "Zb").unwrap();
    file.set_leader_keys(BOLD, "Zc").unwrap();
    let bold = |file: &KeymapFile| {
        let (keymap, mistakes) = file.keymap(&[]);
        assert_eq!(mistakes, []);
        let sequences = keymap.leader.sequences_of(BOLD).into_iter();
        sequences.map(ToOwned::to_owned).collect::<Vec<_>>()
    };
    assert_eq!(bold(&file), ["Zc"]);
    file.set_leader_keys(BOLD, "").unwrap();
    assert!(bold(&file).is_empty());
    file.set_leader_keys(ITALIC, "fb").unwrap();
    assert_eq!(file.keymap(&[]).0.leader.sequences_of(ITALIC), ["fb"]);
    file.reset_leader_keys_of(ITALIC).unwrap();
    file.reset_leader_keys_of(BOLD).unwrap();
    assert_eq!(file, KeymapFile::default());
}
