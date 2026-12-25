const FORBIDDEN: &str = "<>:\"|?*";
const DEVICES: [&str; 6] = ["con", "prn", "aux", "nul", "conin$", "conout$"];
const NUMBERED_DEVICES: [&str; 2] = ["com", "lpt"];
const DEVICE_NUMBERS: &str = "0123456789¹²³";

const REPLACEMENT: char = '_';
const SEPARATORS: &str = "/\\";

pub fn portable_name(name: &str) -> String {
    let is_forbidden = |letter: char| {
        letter.is_control() || FORBIDDEN.contains(letter) || SEPARATORS.contains(letter)
    };
    let mut portable = name.replace(is_forbidden, &REPLACEMENT.to_string());
    if portable.is_empty() || portable.ends_with(['.', ' ']) {
        portable.pop();
        portable.push(REPLACEMENT);
    }
    if names_a_device(&portable) {
        let stem = portable.find('.').unwrap_or(portable.len());
        portable.insert(stem, REPLACEMENT);
    }
    portable
}

pub(crate) fn is_portable(part: &str) -> bool {
    let is_allowed = |letter: char| !letter.is_control() && !FORBIDDEN.contains(letter);
    part.chars().all(is_allowed) && !part.ends_with(['.', ' ']) && !names_a_device(part)
}

fn names_a_device(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or(part);
    let stem = stem.trim_end().to_ascii_lowercase();
    let is_numbered = |device: &str| {
        let number = stem.strip_prefix(device);
        let mut number = number.unwrap_or_default().chars();
        let is_digit = number
            .next()
            .is_some_and(|digit| DEVICE_NUMBERS.contains(digit));
        is_digit && number.next().is_none()
    };
    DEVICES.contains(&stem.as_str()) || NUMBERED_DEVICES.iter().any(|device| is_numbered(device))
}

#[cfg(test)]
mod tests {
    use super::{is_portable, portable_name};
    use proptest::prelude::*;

    #[test]
    fn names_every_system_takes_stay_as_they_are() {
        for name in [
            "The end",
            "1. début.md",
            ".hidden",
            "console",
            "com10",
            "a.b c",
        ] {
            assert_eq!(portable_name(name), name);
        }
    }

    #[test]
    fn names_windows_refuses_are_changed() {
        for (name, portable) in [
            ("Why? Part 1: \"Home\"", "Why_ Part 1_ _Home_"),
            ("a\\b/c", "a_b_c"),
            ("line\nbreak", "line_break"),
            ("the end...", "the end.._"),
            ("blank ", "blank_"),
            ("..", "._"),
            ("", "_"),
            ("con", "con_"),
            ("NUL.notes.md", "NUL_.notes.md"),
            ("aux .md", "aux _.md"),
        ] {
            assert_eq!(portable_name(name), portable, "{name}");
        }
    }

    proptest! {
        #[test]
        fn every_name_becomes_portable(name in "([a.~:/\\\\ %?]|con|com1|\\.\\.|é|\n){0,8}") {
            let portable = portable_name(&name);
            prop_assert!(is_portable(&portable), "{:?}", portable);
            prop_assert_eq!(portable_name(&portable), portable);
        }
    }
}
