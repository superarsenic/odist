use proptest::prelude::*;
use sanat_commands::{Key, Modifiers, Named, Shortcut, Stroke, System};

fn stroke(text: &str) -> Stroke {
    text.parse().unwrap()
}

#[test]
fn shortcuts_are_read_the_way_the_cpp_version_writes_them() {
    assert_eq!(stroke("Ctrl+B"), stroke("ctrl+b"));
    assert_eq!(stroke("Ctrl++").key, Key::Char('+'));
    assert_eq!(
        stroke("Ctrl+Shift++").modifiers,
        stroke("Ctrl+Shift+a").modifiers
    );
    assert_eq!(stroke("+").key, Key::Char('+'));
    assert_eq!(stroke("Ctrl+,").key, Key::Char(','));
    assert_eq!(stroke("Shift+Num+Enter"), stroke("Shift+Return"));
    assert_eq!(stroke("Ctrl+Shift+Backtab"), stroke("Ctrl+Shift+Tab"));
    assert_eq!(stroke("Ctrl+Backtab"), stroke("Ctrl+Shift+Tab"));
    assert_eq!(stroke("Shift+F6").key, Key::Function(6));
    assert_eq!(stroke("Alt+PgDown").key, Key::Named(Named::PageDown));
    assert_eq!(stroke("Ctrl+Ж"), stroke("Ctrl+ж"));
}

#[test]
fn keys_of_a_mac_can_be_written() {
    let read = |text, system| Stroke::read(text, system).unwrap();
    assert_eq!(read("Mod+B", System::Other), stroke("Ctrl+B"));
    assert_eq!(read("Mod+B", System::Mac), stroke("Cmd+B"));
    let command = Modifiers {
        command: true,
        ..Modifiers::NONE
    };
    for text in ["Cmd+B", "Meta+B", "Super+B"] {
        assert_eq!(stroke(text).modifiers, command, "{text}");
    }
    let written = |system| stroke("Cmd+Option+B").written_on(system);
    assert_eq!(written(System::Other), "Meta+Alt+B");
    assert_eq!(written(System::Mac), "Cmd+Option+B");
}

#[test]
fn several_strokes_are_separated_by_spaces_or_commas() {
    let shortcut: Shortcut = "Ctrl+K Ctrl+S".parse().unwrap();
    assert_eq!(shortcut.strokes(), [stroke("Ctrl+K"), stroke("Ctrl+S")]);
    assert_eq!("Ctrl+K, Ctrl+S".parse(), Ok(shortcut));
    let comma: Shortcut = "Ctrl+,, Ctrl+,".parse().unwrap();
    assert_eq!(comma.strokes(), [stroke("Ctrl+,"), stroke("Ctrl+,")]);
    assert_eq!(comma.to_string(), "Ctrl+, Ctrl+,");
    assert_eq!(comma.to_string().parse(), Ok(comma));
}

#[test]
fn what_is_not_a_key_is_named() {
    for text in [
        "",
        " ",
        "Ctrl+",
        "Ctrl+Nonsense",
        "Hyper+B",
        "+B",
        "F0",
        "F36",
        "F999",
        "a++",
        "\u{7}",
        "Ctrl+K Ctrl+K Ctrl+K Ctrl+K Ctrl+K",
    ] {
        let error = text.parse::<Shortcut>().unwrap_err();
        assert_eq!(error.to_string(), format!("“{text}” is not a key"));
    }
}

#[test]
fn keys_used_for_writing_are_recognised() {
    for text in [
        "a",
        "Shift+a",
        "Space",
        "Shift+Space",
        "Enter",
        "Esc",
        "7",
        "ä",
    ] {
        assert!(stroke(text).replaces_typing(), "{text}");
    }
    for text in [
        "Ctrl+a",
        "F2",
        "Shift+F3",
        "Shift+Enter",
        "Shift+Del",
        "Meta+a",
        "Copy",
    ] {
        assert!(!stroke(text).replaces_typing(), "{text}");
    }
}

proptest! {
    #[test]
    fn any_text_is_read_without_failing_and_keys_survive_writing(text in "(Ctrl|Alt|Shift|Num|Meta|F|[+, ]|\\PC){0,12}") {
        if let Ok(shortcut) = text.parse::<Shortcut>() {
            prop_assert_eq!(shortcut.to_string().parse(), Ok(shortcut));
        }
    }
}
