use crate::keys::{BACKSPACE, COMMAND, ENTER, ESCAPE, OPERATOR, control, written_keys};
use odist_commands::Hint;
use std::collections::BTreeMap;
use std::ops::Bound;
use std::sync::Arc;

const COMMENT: char = '"';
const NOTHING: &str = "<nop>";
const SECTION: &str = "Your mappings";
const MORE: &str = "more";
const IGNORED_ARGUMENTS: [&str; 4] = ["<silent>", "<unique>", "<nowait>", "<buffer>"];
const REFUSED_ARGUMENTS: [&str; 2] = ["<expr>", "<script>"];
const LEADER: &str = "leader";
const LONGEST_FILE: usize = 1 << 20;

const NAMED: [(&str, char); 11] = [
    ("esc", ESCAPE),
    ("cr", ENTER),
    ("enter", ENTER),
    ("return", ENTER),
    ("bs", BACKSPACE),
    ("cmd", COMMAND),
    ("op", OPERATOR),
    ("space", ' '),
    ("lt", '<'),
    ("bar", '|'),
    ("bslash", '\\'),
];

const COMMANDS: [(&str, &[MappedMode], bool); 23] = {
    use MappedMode::{Insert, Normal, Pending, Visual};
    [
        ("map", &[Normal, Visual, Pending], true),
        ("map!", &[Insert], true),
        ("nmap", &[Normal], true),
        ("nm", &[Normal], true),
        ("vmap", &[Visual], true),
        ("vm", &[Visual], true),
        ("xmap", &[Visual], true),
        ("imap", &[Insert], true),
        ("im", &[Insert], true),
        ("omap", &[Pending], true),
        ("om", &[Pending], true),
        ("noremap", &[Normal, Visual, Pending], false),
        ("no", &[Normal, Visual, Pending], false),
        ("noremap!", &[Insert], false),
        ("nnoremap", &[Normal], false),
        ("nn", &[Normal], false),
        ("vnoremap", &[Visual], false),
        ("vn", &[Visual], false),
        ("xnoremap", &[Visual], false),
        ("inoremap", &[Insert], false),
        ("ino", &[Insert], false),
        ("onoremap", &[Pending], false),
        ("ono", &[Pending], false),
    ]
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum MappedMode {
    Normal,
    Visual,
    Insert,
    Pending,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mapping {
    pub plays: Arc<[char]>,
    pub is_remapped: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("line {line}: {problem}")]
pub struct MappingMistake {
    pub line: usize,
    pub problem: MappingProblem,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum MappingProblem {
    #[error("the file is larger than 1 MB")]
    TooLarge,
    #[error("“{0}” is not supported here, only mappings and mapleader are")]
    NotSupported(String),
    #[error("a mapping needs the keys to press and the keys they stand for")]
    Incomplete,
    #[error("“{0}” is not a key that can be mapped")]
    NotAKey(String),
    #[error("the leader must be a single key in quotation marks")]
    BadLeader,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    Nothing,
    Waiting,
    Plays(usize, Mapping),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mappings {
    leader: Option<char>,
    entries: BTreeMap<(MappedMode, Vec<char>), Mapping>,
}

impl Mappings {
    pub fn read(text: &str, leader: Option<char>) -> (Self, Vec<MappingMistake>) {
        let mut mappings = Self::default();
        let mut mistakes = Vec::new();
        if text.len() > LONGEST_FILE {
            let problem = MappingProblem::TooLarge;
            return (mappings, vec![MappingMistake { line: 1, problem }]);
        }
        for (at, line) in text.trim_start_matches('\u{FEFF}').lines().enumerate() {
            if let Err(problem) = mappings.read_line(line.trim(), leader) {
                let line = at + 1;
                mistakes.push(MappingMistake { line, problem });
            }
        }
        (mappings, mistakes)
    }

    pub fn leader(&self) -> Option<char> {
        self.leader
    }

    pub(crate) fn find(&self, mode: MappedMode, keys: &[char], is_time_up: bool) -> Found {
        if !is_time_up && self.has_longer(mode, keys) {
            return Found::Waiting;
        }
        (1..=keys.len())
            .rev()
            .find_map(|length| Some((length, self.exactly(mode, &keys[..length])?)))
            .map_or(Found::Nothing, |(length, mapping)| {
                Found::Plays(length, mapping.clone())
            })
    }

    pub(crate) fn exactly(&self, mode: MappedMode, keys: &[char]) -> Option<&Mapping> {
        self.entries.get(&(mode, keys.to_vec()))
    }

    pub(crate) fn has_longer(&self, mode: MappedMode, keys: &[char]) -> bool {
        self.starting_with(mode, keys)
            .any(|(longer, _)| longer.len() > keys.len())
    }

    pub(crate) fn add_hints(&self, mode: MappedMode, pressed: &[char], hints: &mut Vec<Hint>) {
        let mut last = None;
        for (keys, mapping) in self.starting_with(mode, pressed) {
            let Some((next, rest)) = keys[pressed.len()..].split_first() else {
                continue;
            };
            if last.replace(*next) == Some(*next) {
                continue;
            }
            let shown = next.to_string();
            let hint = if rest.is_empty() {
                hint_of(shown, mapping)
            } else {
                Hint {
                    section: SECTION,
                    ..Hint::for_group(shown, MORE)
                }
            };
            match hints.iter_mut().find(|earlier| earlier.keys == hint.keys) {
                Some(earlier) if earlier.group && hint.group => {}
                Some(earlier) => *earlier = hint,
                None => hints.push(hint),
            }
        }
    }

    fn starting_with<'a>(
        &'a self,
        mode: MappedMode,
        keys: &'a [char],
    ) -> impl Iterator<Item = (&'a [char], &'a Mapping)> {
        let from = (mode, keys.to_vec());
        self.entries
            .range((Bound::Included(from), Bound::Unbounded))
            .map(|((mode, keys), mapping)| (*mode, keys.as_slice(), mapping))
            .take_while(move |(found, longer, _)| *found == mode && longer.starts_with(keys))
            .map(|(_, longer, mapping)| (longer, mapping))
    }

    fn read_line(&mut self, line: &str, leader: Option<char>) -> Result<(), MappingProblem> {
        if line.is_empty() || line.starts_with(COMMENT) {
            return Ok(());
        }
        let line = line.trim_start_matches(':');
        let (name, rest) = first_word(line);
        if name == "let" {
            self.leader = Some(leader_in(rest)?);
            return Ok(());
        }
        let known = COMMANDS.iter().find(|(known, ..)| *known == name);
        let Some((_, modes, is_remapped)) = known else {
            return Err(MappingProblem::NotSupported(name.to_owned()));
        };
        let (keys, plays) = first_word(after_arguments(rest)?);
        if keys.is_empty() || plays.is_empty() {
            return Err(MappingProblem::Incomplete);
        }
        let leader = self.leader.or(leader);
        let keys = keys_in(keys, leader)?;
        let plays = if plays.eq_ignore_ascii_case(NOTHING) {
            Vec::new()
        } else {
            keys_in(plays, leader)?
        };
        let mapping = Mapping {
            plays: plays.into(),
            is_remapped: *is_remapped,
        };
        for mode in *modes {
            self.entries.insert((*mode, keys.clone()), mapping.clone());
        }
        Ok(())
    }
}

fn hint_of(keys: String, mapping: &Mapping) -> Hint {
    if let [COMMAND | OPERATOR, id @ .., ENTER] = &*mapping.plays
        && !id.contains(&ENTER)
        && id.contains(&'.')
    {
        let id: String = id.iter().collect();
        return Hint::for_command(keys, &id);
    }
    Hint {
        keys,
        label: written_keys(&mapping.plays),
        section: SECTION,
        ..Hint::default()
    }
}

fn first_word(text: &str) -> (&str, &str) {
    let text = text.trim_start();
    let (word, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
    (word, rest.trim_start())
}

fn after_arguments(text: &str) -> Result<&str, MappingProblem> {
    let mut rest = text;
    loop {
        let (word, following) = first_word(rest);
        let is = |known: &str| word.eq_ignore_ascii_case(known);
        if REFUSED_ARGUMENTS.into_iter().any(is) {
            return Err(MappingProblem::NotSupported(word.to_owned()));
        }
        if !IGNORED_ARGUMENTS.into_iter().any(is) {
            return Ok(rest);
        }
        rest = following;
    }
}

fn leader_in(text: &str) -> Result<char, MappingProblem> {
    let (name, value) = text
        .split_once('=')
        .ok_or_else(|| MappingProblem::NotSupported("let".to_owned()))?;
    if !matches!(name.trim(), "mapleader" | "g:mapleader") {
        return Err(MappingProblem::NotSupported(format!("let {}", name.trim())));
    }
    let value = value.trim();
    let quoted = ['"', '\'']
        .into_iter()
        .find_map(|quote| value.strip_prefix(quote)?.strip_suffix(quote))
        .ok_or(MappingProblem::BadLeader)?;
    let written = match quoted {
        "\\\\" => "\\",
        _ if quoted.starts_with("\\<") => &quoted[1..],
        _ => quoted,
    };
    match keys_in(written, None)?.as_slice() {
        [key] if !key.is_control() => Ok(*key),
        _ => Err(MappingProblem::BadLeader),
    }
}

fn keys_in(text: &str, leader: Option<char>) -> Result<Vec<char>, MappingProblem> {
    let mut keys = Vec::new();
    let mut rest = text;
    while let Some(key) = rest.chars().next() {
        if let Some((name, following)) = name_at(rest) {
            let named = key_named(name, leader)
                .ok_or_else(|| MappingProblem::NotAKey(format!("<{name}>")))?;
            keys.push(named);
            rest = following;
        } else {
            keys.push(key);
            rest = &rest[key.len_utf8()..];
        }
    }
    Ok(keys)
}

fn name_at(text: &str) -> Option<(&str, &str)> {
    let (name, rest) = text.strip_prefix('<')?.split_once('>')?;
    let is_control = name.len() == 3 && name.is_ascii() && name[..2].eq_ignore_ascii_case("c-");
    let is_word = name.starts_with(|first: char| first.is_ascii_alphabetic())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    (is_control || is_word).then_some((name, rest))
}

fn key_named(name: &str, leader: Option<char>) -> Option<char> {
    let name = name.to_ascii_lowercase();
    if name == LEADER {
        return leader;
    }
    if let Some(letter) = name.strip_prefix("c-") {
        let mut letters = letter.chars();
        let letter = letters.next().filter(|_| letters.next().is_none())?;
        return match letter {
            '[' => Some(ESCAPE),
            _ => letter.is_ascii_lowercase().then(|| control(letter)),
        };
    }
    let known = NAMED.iter().find(|(known, _)| *known == name);
    known.map(|(_, key)| *key)
}
