use odist_commands::{
    COMMANDS, CannotAssign, Focus, Key, KeyInput, KeyPress, Keymap, Modifiers, Named, Outcome,
    Shortcut, Stroke, System, Typed,
};
use proptest::prelude::*;

const FIND: &str = "editor.find";
const LINK: &str = "editor.link.edit";
const NUMBERED: &str = "editor.list.number";

fn shortcut(text: &str) -> Shortcut {
    text.parse().unwrap()
}

fn press(text: &str) -> KeyPress {
    let Stroke { modifiers, key } = text.parse().unwrap();
    KeyPress::new(modifiers, key)
}

fn pressed(keymap: &Keymap, press: &KeyPress) -> Outcome {
    KeyInput::default().press(keymap, Focus::Document, press, None)
}

fn run(commands: &[&str]) -> Outcome {
    Outcome::Run(commands.iter().map(|id| (*id).to_owned()).collect())
}

fn keymap_with(command: &str, shortcuts: &[&str]) -> Keymap {
    let mut keymap = Keymap::of_system(System::Other);
    keymap.assign(
        command,
        shortcuts.iter().map(|text| shortcut(text)).collect(),
    );
    keymap
}

#[test]
fn a_shortcut_runs_its_command_and_other_keys_are_left_alone() {
    let keymap = Keymap::of_system(System::Other);
    assert_eq!(
        pressed(&keymap, &press("Ctrl+B")),
        run(&["editor.format.bold"])
    );
    assert_eq!(
        pressed(&keymap, &press("F2")),
        run(&["workspace.renameChapter"])
    );
    assert_eq!(pressed(&keymap, &press("b").typing('b')), Outcome::Unused);
    assert_eq!(pressed(&keymap, &press("Meta+B")), Outcome::Unused);
}

#[test]
fn a_shared_shortcut_names_the_more_specific_command_first() {
    let keymap = Keymap::of_system(System::Other);
    assert_eq!(
        pressed(&keymap, &press("Alt+Shift+Up")),
        run(&[
            "editor.table.moveRowUp",
            "editor.paragraph.moveUp",
            "editor.section.moveUp"
        ])
    );
}

#[test]
fn rebinding_a_shortcut_moves_it_from_its_previous_command() {
    let keymap = keymap_with("editor.style.apply.heading3", &["Ctrl+1"]);
    assert_eq!(
        pressed(&keymap, &press("Ctrl+1")),
        run(&["editor.style.apply.heading3"])
    );
    assert!(keymap.shortcuts("workspace.chapter1").is_empty());
    assert_eq!(pressed(&keymap, &press("Alt+3")), Outcome::Unused);
}

#[test]
fn list_shortcuts_follow_the_number_row_on_every_keyboard_layout() {
    let keymap = Keymap::of_system(System::Other);
    let finnish = press("Ctrl+Shift+/").at_us_key('7');
    let french = press("Ctrl+Shift+7").at_us_key('7');
    let american = press("Ctrl+Shift+&").at_us_key('7');
    for press in [finnish, french, american] {
        assert_eq!(pressed(&keymap, &press), run(&[NUMBERED]), "{press:?}");
    }
}

#[test]
fn digits_work_where_the_number_row_types_letters() {
    let keymap = Keymap::of_system(System::Other);
    let french = press("Alt+é").typing('é').at_us_key('2');
    let french_quote = press("Alt+\"").typing('"').at_us_key('3');
    assert_eq!(
        pressed(&keymap, &french_quote),
        run(&["editor.style.apply.heading3"])
    );
    let czech = press("Ctrl+š").typing('š').at_us_key('3');
    assert_eq!(
        pressed(&keymap, &french),
        run(&["editor.style.apply.heading2"])
    );
    assert_eq!(pressed(&keymap, &czech), run(&["workspace.chapter3"]));
}

#[test]
fn a_key_named_by_its_character_comes_before_its_place() {
    let keymap = Keymap::of_system(System::Other);
    let french_minus = press("Ctrl+-").at_us_key('6');
    assert_eq!(pressed(&keymap, &french_minus), run(&["view.zoomOut"]));
    let german_z = press("Ctrl+z").at_us_key('y');
    assert_eq!(pressed(&keymap, &german_z), run(&["editor.undo"]));
    let dvorak = press("Ctrl+x").at_us_key('b');
    assert_eq!(pressed(&keymap, &dvorak), run(&["editor.cut"]));
}

#[test]
fn letters_are_found_by_place_on_layouts_without_latin_letters() {
    let keymap = Keymap::of_system(System::Other);
    for (key, us_key, command) in [
        ("Ctrl+и", 'b', "editor.format.bold"),
        ("Ctrl+β", 'b', "editor.format.bold"),
        ("Ctrl+б", ',', "editor.format.subscript"),
        ("Ctrl+Shift+Э", '\'', ""),
    ] {
        let expected = match command {
            "" => Outcome::Unused,
            _ => run(&[command]),
        };
        assert_eq!(
            pressed(&keymap, &press(key).at_us_key(us_key)),
            expected,
            "{key}"
        );
    }
    let bound = keymap_with(LINK, &["Ctrl+и"]);
    assert_eq!(
        pressed(&bound, &press("Ctrl+и").at_us_key('b')),
        run(&[LINK])
    );
}

#[test]
fn shifted_symbols_match_with_and_without_shift() {
    let keymap = Keymap::of_system(System::Other);
    let larger = run(&["editor.format.larger"]);
    assert_eq!(
        pressed(&keymap, &press("Ctrl+Shift+>").at_us_key('.')),
        larger
    );
    assert_eq!(
        pressed(&keymap, &press("Ctrl+Shift+:").at_us_key('.')),
        larger
    );
    assert_eq!(
        pressed(&keymap, &press("Ctrl+Shift+_").at_us_key('-')),
        run(&["view.zoomOut"])
    );
    assert_eq!(
        pressed(&keymap, &press("Ctrl+Shift+Z")),
        run(&["editor.redo"])
    );
    assert_eq!(
        pressed(&keymap, &press("Ctrl+Shift+X")),
        run(&["editor.format.strikethrough"])
    );
}

#[test]
fn alt_graph_types_and_ctrl_with_alt_runs() {
    let keymap = Keymap::of_system(System::Other);
    let micro = press("Ctrl+Alt+N").typing('µ');
    assert_eq!(pressed(&keymap, &micro), run(&["editor.comment.add"]));
    let with_alt_graph = KeyPress {
        is_alt_graph: true,
        ..micro
    };
    assert_eq!(pressed(&keymap, &with_alt_graph), Outcome::Unused);
    let types_nothing = KeyPress {
        typed: Typed::Nothing,
        ..with_alt_graph
    };
    assert_eq!(
        pressed(&keymap, &types_nothing),
        run(&["editor.comment.add"])
    );
}

#[test]
fn dead_keys_go_on_to_the_input_method() {
    let keymap = Keymap::of_system(System::Other);
    let dead = KeyPress {
        typed: Typed::Dead('´'),
        ..press("´").at_us_key('=')
    };
    assert_eq!(pressed(&keymap, &dead), Outcome::Unused);
}

#[test]
fn several_keys_in_a_row_wait_for_the_next() {
    let keymap = keymap_with(FIND, &["Ctrl+Alt+X Ctrl+S", "Ctrl+Alt+X Ctrl+T Ctrl+U"]);
    let mut input = KeyInput::default();
    let mut feed = |text: &str| {
        let outcome = input.press(&keymap, Focus::Document, &press(text), None);
        (outcome, input.is_waiting(), input.pending_keys())
    };
    assert_eq!(
        feed("Ctrl+Alt+X"),
        (
            Outcome::Waiting,
            true,
            press("Ctrl+Alt+X").strokes()[0].to_string()
        )
    );
    assert_eq!(feed("Ctrl+S"), (run(&[FIND]), false, String::new()));
    feed("Ctrl+Alt+X");
    assert_eq!(feed("Ctrl+B"), (Outcome::Taken, false, String::new()));
    feed("Ctrl+Alt+X");
    assert_eq!(feed("Esc"), (Outcome::Taken, false, String::new()));
    assert_eq!(feed("Ctrl+S").0, run(&["document.checkpoint"]));
    feed("Ctrl+Alt+X");
    assert_eq!(feed("Ctrl+T").2, shortcut("Ctrl+Alt+X Ctrl+T").to_string());
    assert_eq!(feed("Ctrl+U").0, run(&[FIND]));
}

#[test]
fn a_shortcut_that_begins_another_runs_when_time_is_up_or_another_key_follows() {
    let mut keymap = Keymap::of_system(System::Other);
    keymap.assign(FIND, vec![shortcut("Ctrl+K Ctrl+S")]);
    let mut input = KeyInput::default();
    let mut feed = |text: &str| input.press(&keymap, Focus::Document, &press(text), None);
    assert_eq!(feed("Ctrl+K"), Outcome::Waiting);
    assert_eq!(feed("a"), Outcome::RunAndPressAgain(vec![LINK.to_owned()]));
    assert_eq!(feed("Ctrl+K"), Outcome::Waiting);
    assert_eq!(input.time_is_up(&keymap), run(&[LINK]));
    assert!(!input.is_waiting());

    let other = keymap_with(FIND, &["Ctrl+Alt+X Ctrl+S"]);
    input.press(&other, Focus::Document, &press("Ctrl+Alt+X"), None);
    assert_eq!(input.time_is_up(&other), Outcome::Taken);
}

#[test]
fn hints_name_the_keys_that_can_follow() {
    let keymap = keymap_with(FIND, &["Ctrl+Alt+X Ctrl+S", "Ctrl+Alt+X A B"]);
    let mut input = KeyInput::default();
    assert!(input.hints(&keymap).is_empty());
    input.press(&keymap, Focus::Document, &press("Ctrl+Alt+X"), None);
    let hints = input.hints(&keymap);
    let shown: Vec<_> = hints
        .iter()
        .map(|hint| (hint.keys.as_str(), hint.label.as_str(), hint.group))
        .collect();
    assert_eq!(shown, [("Ctrl+S", "Find…", false), ("A", "more", true)]);
}

#[test]
fn vim_comes_before_shortcuts_and_only_in_the_document() {
    let keymap = Keymap::of_system(System::Other);
    let find = press("Ctrl+F");
    let ask = |focus, takes: bool| {
        let mut asked = 0;
        let mut vim = |_: &KeyPress| {
            asked += 1;
            takes
        };
        let outcome = KeyInput::default().press(&keymap, focus, &find, Some(&mut vim));
        (outcome, asked)
    };
    assert_eq!(ask(Focus::Document, true), (Outcome::Taken, 1));
    assert_eq!(ask(Focus::Document, false), (run(&[FIND]), 1));
    assert_eq!(ask(Focus::Panel, true), (run(&[FIND]), 0));
    assert_eq!(ask(Focus::FindBar, true), (run(&[FIND]), 0));
    assert_eq!(ask(Focus::Dialog, true), (Outcome::Unused, 0));
}

#[test]
fn a_begun_shortcut_is_finished_before_vim_is_asked() {
    let keymap = keymap_with(FIND, &["Ctrl+Alt+X S"]);
    let mut input = KeyInput::default();
    input.press(
        &keymap,
        Focus::Document,
        &press("Ctrl+Alt+X"),
        Some(&mut |_| false),
    );
    let outcome = input.press(&keymap, Focus::Document, &press("s"), Some(&mut |_| true));
    assert_eq!(outcome, run(&[FIND]));
}

#[test]
fn the_find_bar_runs_only_commands_for_finding() {
    let keymap = Keymap::of_system(System::Other);
    let outcome =
        |text: &str| KeyInput::default().press(&keymap, Focus::FindBar, &press(text), None);
    assert_eq!(outcome("F3"), run(&["editor.findNext"]));
    assert_eq!(outcome("Ctrl+B"), Outcome::Unused);

    let bold = keymap_with("editor.format.bold", &["Ctrl+Alt+X B"]);
    let mut input = KeyInput::default();
    let begun = input.press(&bold, Focus::FindBar, &press("Ctrl+Alt+X"), None);
    assert_eq!(begun, Outcome::Unused);
}

#[test]
fn a_dialog_forgets_a_begun_shortcut() {
    let keymap = keymap_with(FIND, &["Ctrl+Alt+X S"]);
    let mut input = KeyInput::default();
    input.press(&keymap, Focus::Document, &press("Ctrl+Alt+X"), None);
    input.press(&keymap, Focus::Dialog, &press("a"), None);
    assert!(!input.is_waiting());
}

#[test]
fn a_new_shortcut_needs_a_modifier_and_a_free_key() {
    let keymap = Keymap::of_system(System::Other);
    let assign = |text: &str| keymap.stroke_for(FIND, &press(text));
    assert_eq!(
        assign("Ctrl+Alt+Shift+Q"),
        Ok("Ctrl+Alt+Shift+Q".parse().unwrap())
    );
    assert_eq!(assign("Shift+F8"), Ok("Shift+F8".parse().unwrap()));
    assert_eq!(assign("Ctrl+F"), Ok("Ctrl+F".parse().unwrap()));
    for text in ["a", "Shift+A", "Enter"] {
        assert_eq!(assign(text), Err(CannotAssign::NeedsModifier));
    }
    let taken = assign("Ctrl+B").unwrap_err();
    assert_eq!(taken.to_string(), "Already used by “Bold”");
}

#[test]
fn keys_are_shown_with_the_leader_only_in_vim_mode() {
    let mut keymap = Keymap::of_system(System::Other);
    let rename = "workspace.renameChapter";
    assert_eq!(keymap.keys_of(rename, false), "F2");
    assert_eq!(keymap.keys_of(rename, true), "F2 · Space c r");
    assert_eq!(keymap.keys_of("editor.table.merge", false), "");
    keymap.leader.key = Some(',');
    assert_eq!(keymap.keys_of("editor.table.merge", true), ", t c m");
    keymap.leader.key = None;
    assert_eq!(keymap.keys_of(rename, true), "F2");
}

proptest! {
    #[test]
    fn any_keys_in_any_order_are_answered(keys in proptest::collection::vec(
        (any::<[bool; 6]>(), prop_oneof![Just('k'), Just('s'), any::<char>()], proptest::option::of(any::<char>())), 0..12,
    )) {
        let keymap = keymap_with(FIND, &["Ctrl+K Ctrl+S", "Ctrl+K K Ctrl+S"]);
        let mut input = KeyInput::default();
        for ([control, alt, shift, command, is_alt_graph, is_dead], character, us_key) in keys {
            let modifiers = Modifiers { control, alt, shift, command };
            let key = Key::from_character(character).unwrap_or(Key::Named(Named::Tab));
            let typed = if is_dead { Typed::Dead(character) } else { Typed::Char(character) };
            let press = KeyPress { modifiers, key, typed, us_key, is_alt_graph };
            let outcome = input.press(&keymap, Focus::Document, &press, None);
            prop_assert_eq!(outcome == Outcome::Waiting, input.is_waiting());
            let _ = press.latin_character();
        }
    }
}

#[test]
fn a_text_field_keeps_its_editing_keys_and_leaves_the_other_shortcuts() {
    let keymap = Keymap::default();
    let outcome = |focus, text: &str| KeyInput::default().press(&keymap, focus, &press(text), None);
    for keys in ["Mod+A", "Mod+C", "Mod+X", "Mod+V", "Mod+Z", "Mod+Y"] {
        assert_eq!(outcome(Focus::TextField, keys), Outcome::Unused, "{keys}");
        assert_ne!(outcome(Focus::Panel, keys), Outcome::Unused, "{keys}");
    }
    assert_eq!(outcome(Focus::TextField, "Mod+F"), run(&[FIND]));
}

#[test]
fn keys_pressed_while_writing_a_comment_never_change_the_text() {
    let keymap = Keymap::default();
    let outcome = |focus, text: &str| KeyInput::default().press(&keymap, focus, &press(text), None);
    let is_heading = |id: &str| id == "editor.style.apply.heading1";
    let heading = COMMANDS.iter().find(|command| is_heading(command.id));
    let heading = heading.unwrap().keys()[0];
    for keys in ["Mod+B", "Mod+Enter", "Shift+Enter", "Mod+Alt+T", heading] {
        assert_eq!(outcome(Focus::Comment, keys), Outcome::Unused, "{keys}");
        assert_ne!(outcome(Focus::TextField, keys), Outcome::Unused, "{keys}");
    }
    assert_eq!(outcome(Focus::Comment, "Mod+Z"), Outcome::Unused);
    assert_eq!(
        outcome(Focus::Comment, "Mod+N"),
        run(&["workspace.newChapter"])
    );
}
