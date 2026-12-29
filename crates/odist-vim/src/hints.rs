use crate::command::{Operator, REGISTER_PREFIX, SURROUND, parse_normal};
use crate::mode::Mode;
use crate::windows::{WINDOW_KEYS, WINDOW_PREFIX};
use odist_commands::Hint;

struct Section(&'static str, &'static [(&'static str, &'static str)]);

const REGISTERS: &[Section] = &[Section(
    "Registers",
    &[
        ("a–z", "own register"),
        ("A–Z", "add to own register"),
        ("0", "last copied"),
        ("1–9", "deleted lines, newest first"),
        ("-", "last deleted words"),
        ("+", "clipboard"),
        ("_", "keep nothing"),
    ],
)];

const WITH_REGISTER: &[Section] = &[Section(
    "With the register",
    &[
        ("y", "copy"),
        ("d", "delete"),
        ("c", "change"),
        ("p", "put after"),
        ("P", "put before"),
    ],
)];

const AFTER_OPERATOR: &[Section] = &[
    Section("Objects", &[("i", "inside object"), ("a", "around object")]),
    Section(
        "Lines",
        &[
            ("", "whole line"),
            ("j", "line and next"),
            ("k", "line and previous"),
            ("}", "to next paragraph"),
            ("G", "to last line"),
        ],
    ),
    Section(
        "Words",
        &[
            ("w", "to next word"),
            ("e", "to end of word"),
            ("b", "to previous word"),
        ],
    ),
    Section(
        "Within the line",
        &[("$", "to end of line"), ("0", "to start of line")],
    ),
    Section(
        "Find",
        &[
            ("f", "to character"),
            ("t", "till character"),
            ("%", "to matching bracket"),
        ],
    ),
];

const INSIDE: &[Section] = &[
    Section(
        "Prose",
        &[
            ("w", "word"),
            ("W", "WORD"),
            ("s", "sentence"),
            ("p", "paragraph"),
            ("h", "text under the heading"),
        ],
    ),
    Section(
        "Table",
        &[
            ("c", "cell"),
            ("r", "text in the row"),
            ("C", "text in the column"),
            ("t", "text in the table"),
        ],
    ),
    QUOTES,
    BRACKETS,
];

const AROUND: &[Section] = &[
    Section(
        "Prose",
        &[
            ("w", "word"),
            ("W", "WORD"),
            ("s", "sentence"),
            ("p", "paragraph"),
            ("h", "heading and its text"),
        ],
    ),
    Section(
        "Table",
        &[
            ("c", "whole table"),
            ("r", "row"),
            ("C", "column"),
            ("t", "whole table"),
        ],
    ),
    QUOTES,
    BRACKETS,
];

const QUOTES: Section = Section(
    "Quotes",
    &[
        ("\"", "double quotes"),
        ("'", "single quotes"),
        ("`", "backticks"),
    ],
);

const BRACKETS: Section = Section(
    "Brackets",
    &[
        ("(", "parentheses"),
        ("[", "brackets"),
        ("{", "braces"),
        ("<", "angle brackets"),
    ],
);

const AFTER_G_BY_LINE: &[Section] = &[
    Section(
        "Go to",
        &[
            ("g", "first line"),
            ("j", "next paragraph"),
            ("k", "previous paragraph"),
        ],
    ),
    AFTER_G_WITHIN,
    AFTER_G_CASE,
];

const AFTER_G_BY_PARAGRAPH: &[Section] = &[
    Section(
        "Go to",
        &[
            ("g", "first line"),
            ("j", "next line on screen"),
            ("k", "previous line on screen"),
        ],
    ),
    AFTER_G_WITHIN,
    AFTER_G_CASE,
];

const AFTER_G_WITHIN: Section = Section(
    "Go to",
    &[
        ("h", "column to the left"),
        ("l", "column to the right"),
        ("e", "end of the previous word"),
        ("0", "start of the paragraph"),
        ("$", "end of the paragraph"),
        ("x", "open the link"),
        ("v", "select the same again"),
    ],
);

const AFTER_G_CASE: Section = Section(
    "Change",
    &[
        ("u", "lower case"),
        ("U", "upper case"),
        ("~", "switch case"),
    ],
);

const SIGNS: &[Section] = &[
    Section(
        "Brackets",
        &[
            (")", "( )"),
            ("(", "( ) with spaces"),
            ("]", "[ ]"),
            ("}", "{ }"),
            (">", "< >"),
        ],
    ),
    Section(
        "Quotes",
        &[
            ("\"", "straight double quotes"),
            ("'", "straight single quotes"),
            ("q", "double quotes “ ”"),
            ("Q", "single quotes ‘ ’"),
            ("`", "backticks"),
        ],
    ),
    Section(
        "Format",
        &[
            ("*", "bold"),
            ("/", "italic"),
            ("_", "underline"),
            ("~", "strikethrough"),
        ],
    ),
];

const NEXT_PLACES: &[Section] = &[Section(
    "Go to",
    &[
        ("]", "next heading"),
        ("h", "next heading of this level"),
        ("t", "next table"),
        ("r", "next row"),
        ("|", "next cell"),
        ("f", "next footnote"),
        ("s", "next unknown word"),
    ],
)];

const PREVIOUS_PLACES: &[Section] = &[Section(
    "Go to",
    &[
        ("[", "previous heading"),
        ("h", "previous heading of this level"),
        ("t", "previous table"),
        ("r", "previous row"),
        ("|", "previous cell"),
        ("f", "previous footnote"),
        ("s", "previous unknown word"),
    ],
)];

const AFTER_Z: &[Section] = &[
    Section(
        "Line of the cursor",
        &[
            ("t", "to the top"),
            ("z", "to the middle"),
            ("b", "to the bottom"),
        ],
    ),
    Section(
        "Spelling",
        &[("=", "suggestions"), ("g", "add to your dictionary")],
    ),
];

const RECORDED: &[Section] = &[Section(
    "Record",
    &[("a–z", "a new macro"), ("A–Z", "add to a macro")],
)];
const PLAYED: &[Section] = &[Section(
    "Play",
    &[("a–z", "macro"), ("@", "the last one again")],
)];
const NEW_MARK: &[Section] = &[Section("Type", &[("a–z", "name of the mark")])];
const REPLACEMENT: &[Section] = &[Section("Type", &[("…", "replacement character")])];
const CHARACTER: &[Section] = &[Section("Type", &[("…", "character to find")])];
const MARK_LINES: &[Section] = &[Section(
    "Go to",
    &[
        ("a–z", "line of the mark"),
        ("'", "back to before the last jump"),
    ],
)];
const MARK_PLACES: &[Section] = &[Section(
    "Go to",
    &[
        ("a–z", "place of the mark"),
        ("`", "back to before the last jump"),
    ],
)];

pub fn hints_after(pending: &[char], mode: Mode, uses_display_lines: bool) -> Vec<Hint> {
    let mut keys = without_counts(pending);
    let is_visual = mode.is_visual();
    match keys.as_slice() {
        [WINDOW_PREFIX, ..] => return window_hints(),
        [REGISTER_PREFIX] => return listed(REGISTERS, ""),
        [REGISTER_PREFIX, _] => {
            return grouped(listed(WITH_REGISTER, ""), |hint| {
                ["y", "d", "c"].contains(&hint.keys.as_str())
            });
        }
        [REGISTER_PREFIX, _, ..] => drop(keys.drain(..2)),
        _ => {}
    }
    match keys.as_slice() {
        ['S'] if is_visual => return listed(SIGNS, ""),
        ['d' | 'c', SURROUND] | ['c', SURROUND, _] if !is_visual => return listed(SIGNS, ""),
        ['y', SURROUND, rest @ ..] if !is_visual => {
            let extent = [&['y'], rest].concat();
            if parse_normal(&extent).is_ok() {
                return listed(SIGNS, "");
            }
            if rest.is_empty() {
                return after_operator(&SURROUND.to_string());
            }
            return hints_after(&extent, mode, uses_display_lines);
        }
        _ => {}
    }
    if let (false, Some(operator)) = (is_visual, only_operator(&keys)) {
        let mut hints = after_operator(&operator.key().to_string());
        if matches!(
            operator,
            Operator::Delete | Operator::Change | Operator::Yank
        ) {
            hints.push(Hint {
                keys: SURROUND.to_string(),
                label: surrounding_label(operator).to_owned(),
                section: "Surround",
                group: true,
                ..Hint::default()
            });
        }
        return hints;
    }
    let Some(last) = keys.last() else {
        return Vec::new();
    };
    match last {
        'i' if starts_object(&keys, is_visual) => listed(INSIDE, ""),
        'a' if starts_object(&keys, is_visual) => listed(AROUND, ""),
        'g' => {
            let sections = if uses_display_lines {
                AFTER_G_BY_LINE
            } else {
                AFTER_G_BY_PARAGRAPH
            };
            grouped(listed(sections, ""), |hint| hint.section == "Change")
        }
        ']' => listed(NEXT_PLACES, ""),
        '[' => listed(PREVIOUS_PLACES, ""),
        'z' if !is_visual => listed(AFTER_Z, ""),
        'q' => listed(RECORDED, ""),
        '@' => listed(PLAYED, ""),
        'm' => listed(NEW_MARK, ""),
        '\'' => listed(MARK_LINES, ""),
        '`' => listed(MARK_PLACES, ""),
        'r' => listed(REPLACEMENT, ""),
        key if takes_character(*key) => listed(CHARACTER, ""),
        _ => Vec::new(),
    }
}

fn after_operator(repeated_key: &str) -> Vec<Hint> {
    grouped(listed(AFTER_OPERATOR, repeated_key), |hint| {
        hint.section == "Objects"
    })
}

fn surrounding_label(operator: Operator) -> &'static str {
    match operator {
        Operator::Delete => "remove brackets, quotes, bold",
        Operator::Change => "change brackets, quotes, bold",
        _ => "add brackets, quotes, bold",
    }
}

pub fn takes_character(key: char) -> bool {
    matches!(key, 'r' | 'f' | 'F' | 't' | 'T')
}

fn without_counts(pending: &[char]) -> Vec<char> {
    let mut keys = Vec::new();
    for key in pending {
        if !key.is_ascii_digit() || (*key == '0' && !keys.is_empty()) {
            keys.push(*key);
        }
    }
    keys
}

fn only_operator(keys: &[char]) -> Option<Operator> {
    match keys {
        [key] => Operator::from_key(*key),
        ['g', key] => Operator::from_key_after_g(*key),
        _ => None,
    }
}

fn starts_object(keys: &[char], is_visual: bool) -> bool {
    let before = &keys[..keys.len() - 1];
    if is_visual {
        before.is_empty()
    } else {
        only_operator(before).is_some()
    }
}

fn listed(sections: &'static [Section], repeated_key: &str) -> Vec<Hint> {
    sections
        .iter()
        .flat_map(|Section(section, entries)| {
            entries.iter().map(|(keys, label)| Hint {
                keys: if keys.is_empty() { repeated_key } else { keys }.to_owned(),
                label: (*label).to_owned(),
                section,
                ..Hint::default()
            })
        })
        .collect()
}

fn grouped(mut hints: Vec<Hint>, is_group: impl Fn(&Hint) -> bool) -> Vec<Hint> {
    for hint in &mut hints {
        hint.group = is_group(hint);
    }
    hints
}

fn window_hints() -> Vec<Hint> {
    WINDOW_KEYS
        .iter()
        .filter(|entry| !entry.is_hidden)
        .map(|entry| Hint {
            keys: entry.key.to_string(),
            label: entry.label.to_owned(),
            section: entry.section,
            ..Hint::default()
        })
        .collect()
}
