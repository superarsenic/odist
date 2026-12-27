use crate::keys::control;

pub const WINDOW_PREFIX: char = control('w');

pub struct WindowKey {
    pub key: char,
    pub command: &'static str,
    pub label: &'static str,
    pub section: &'static str,
    pub is_hidden: bool,
}

const fn shown(
    key: char,
    command: &'static str,
    label: &'static str,
    section: &'static str,
) -> WindowKey {
    WindowKey {
        key,
        command,
        label,
        section,
        is_hidden: false,
    }
}

pub const WINDOW_KEYS: [WindowKey; 16] = [
    shown('v', "view.split.right", "split to the right", "Split"),
    shown('s', "view.split.down", "split downwards", "Split"),
    shown('q', "view.split.close", "close this split", "Split"),
    WindowKey {
        is_hidden: true,
        ..shown('c', "view.split.close", "close this split", "Split")
    },
    shown('o', "view.split.only", "close the others", "Split"),
    shown('>', "view.split.wider", "wider", "Size"),
    shown('<', "view.split.narrower", "narrower", "Size"),
    shown('+', "view.split.taller", "taller", "Size"),
    shown('-', "view.split.shorter", "shorter", "Size"),
    shown('=', "view.split.equalize", "make them equal", "Split"),
    shown('h', "view.split.focusLeft", "to the left", "Go"),
    shown('j', "view.split.focusDown", "below", "Go"),
    shown('k', "view.split.focusUp", "above", "Go"),
    shown('l', "view.split.focusRight", "to the right", "Go"),
    shown('w', "view.split.next", "next", "Go"),
    shown('W', "view.split.previous", "previous", "Go"),
];

pub fn window_command(key: char) -> Option<&'static str> {
    WINDOW_KEYS
        .iter()
        .find(|entry| {
            entry.key == key || (entry.key.is_ascii_lowercase() && control(entry.key) == key)
        })
        .map(|entry| entry.command)
}
