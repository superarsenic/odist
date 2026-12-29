#![cfg(windows)]
#![allow(clippy::unwrap_used)]

use std::fs;

fn bytes_of(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

fn value_of(program: &[u8], name: &str) -> String {
    let name = bytes_of(&format!("{name}\0"));
    let start = program
        .windows(name.len())
        .position(|part| part == name)
        .unwrap();
    let units = program[start + name.len()..].as_chunks().0.iter();
    let units = units.map(|unit| u16::from_le_bytes(*unit));
    let value: Vec<u16> = units
        .skip_while(|unit| *unit == 0)
        .take_while(|unit| *unit != 0)
        .collect();
    String::from_utf16(&value).unwrap()
}

#[test]
fn the_program_names_itself_and_its_version_to_windows() {
    let program = fs::read(env!("CARGO_BIN_EXE_odist-app")).unwrap();
    for name in ["ProductName", "FileDescription"] {
        assert_eq!(value_of(&program, name), "Odist", "{name}");
    }
    for name in ["ProductVersion", "FileVersion"] {
        assert_eq!(value_of(&program, name), env!("CARGO_PKG_VERSION"));
    }
}
