use crate::command::{Command, belongs_to_project};
use crate::entry_lines::EntryLines;
use crate::keymap::{Keymap, default_shortcuts};
use crate::leader::{DEFAULT_LEADER, Leader, spelled};
use crate::list::COMMANDS;
use crate::shortcut::Shortcut;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::sync::LazyLock;

const MAX_FILE_BYTES: usize = 1 << 20;
const MAX_SHORTCUTS: usize = 16;
const MAX_SEQUENCE: usize = 8;
const LEADER: &str = "leader";
const SHORTCUTS: &str = "shortcuts";
const LEADER_KEYS: &str = "leaderKeys";
const COMMAND_TITLES: &str = "commands";
const SPACE: &str = "Space";
static EMPTY: LazyLock<Map<String, Value>> = LazyLock::new(Map::new);
const BYTE_ORDER_MARK: char = '\u{FEFF}';

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum KeymapError {
    #[error("the file is larger than 1 MB")]
    TooLarge,
    #[error("line {line}: {reason}")]
    Unreadable { line: usize, reason: String },
    #[error("line 1: it must start with {{")]
    NotAnObject,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("line {line}, {entry}: {problem}")]
pub struct Mistake {
    pub line: usize,
    pub entry: String,
    pub problem: Problem,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Problem {
    #[error("this must be a group of entries in {{ }}")]
    NotAGroup,
    #[error("this must be a text in quotation marks")]
    NotText,
    #[error("the leader “{0}” must be a single key")]
    LeaderIsNotOneKey(String),
    #[error("“{0}” is not a key")]
    NotAKey(String),
    #[error("“{0}” is needed for typing; add Ctrl or Alt")]
    NeededForTyping(String),
    #[error("a command can have {MAX_SHORTCUTS} shortcuts at most")]
    TooManyShortcuts,
    #[error("a leader sequence has 1 to {MAX_SEQUENCE} keys")]
    BadSequence,
    #[error("there is no command “{0}”")]
    UnknownCommand(String),
    #[error("“{shortcut}” was given to {earlier} before; it now belongs to this command")]
    GivenTwice { shortcut: String, earlier: String },
    #[error("this hides the longer sequences that begin with it")]
    HidesLonger,
    #[error("this can't be reached, because “{0}” already runs a command")]
    Unreachable(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct KeymapFile {
    content: Map<String, Value>,
    lines: EntryLines,
}

struct Reader<'a> {
    file: &'a KeymapFile,
    commands_of_project: &'a [&'a str],
    keymap: Keymap,
    mistakes: Vec<Mistake>,
}

impl Default for KeymapFile {
    fn default() -> Self {
        let mut content = Map::new();
        content.insert(LEADER.to_owned(), SPACE.into());
        content.insert(SHORTCUTS.to_owned(), json!({}));
        content.insert(LEADER_KEYS.to_owned(), json!({}));
        Self {
            content,
            lines: EntryLines::default(),
        }
    }
}

impl KeymapFile {
    pub fn read(text: &str) -> Result<Self, KeymapError> {
        if text.len() > MAX_FILE_BYTES {
            return Err(KeymapError::TooLarge);
        }
        let text = text.strip_prefix(BYTE_ORDER_MARK).unwrap_or(text);
        if text.trim().is_empty() {
            return Ok(Self {
                content: Map::new(),
                lines: EntryLines::default(),
            });
        }
        match serde_json::from_str(text) {
            Ok(Value::Object(content)) => Ok(Self {
                content,
                lines: EntryLines::of_valid_json(text),
            }),
            Ok(_) => Err(KeymapError::NotAnObject),
            Err(error) => Err(unreadable(&error)),
        }
    }

    pub fn of_content(content: Map<String, Value>) -> Self {
        Self {
            content,
            lines: EntryLines::default(),
        }
    }

    pub const fn content(&self) -> &Map<String, Value> {
        &self.content
    }

    pub fn write(&self) -> String {
        format!("{:#}\n", Value::Object(self.content.clone()))
    }

    pub fn keymap(&self, commands_of_project: &[&str]) -> (Keymap, Vec<Mistake>) {
        let mut reader = Reader {
            file: self,
            commands_of_project,
            keymap: Keymap::default(),
            mistakes: Vec::new(),
        };
        reader.read_leader();
        reader.read_shortcuts();
        reader.read_leader_keys();
        reader.mistakes.sort_by_key(|mistake| mistake.line);
        (reader.keymap, reader.mistakes)
    }

    pub fn set_leader(&mut self, key: Option<char>) {
        let written = match key {
            Some(DEFAULT_LEADER) => SPACE.to_owned(),
            Some(key) => key.to_string(),
            None => String::new(),
        };
        self.content.insert(LEADER.to_owned(), written.into());
    }

    pub fn set_shortcuts(&mut self, command: &str, shortcuts: &[Shortcut]) -> Result<(), Problem> {
        let entries = self.group(SHORTCUTS)?;
        for (other, written) in entries.iter_mut() {
            if other != command {
                release(written, shortcuts);
            }
        }
        if shortcuts == default_shortcuts(command) {
            entries.shift_remove(command);
        } else {
            let texts: Vec<Value> = shortcuts.iter().map(|one| one.to_string().into()).collect();
            entries.insert(command.to_owned(), texts.into());
        }
        Ok(())
    }

    pub fn reset_shortcuts(&mut self, command: &str) -> Result<(), Problem> {
        self.set_shortcuts(command, &default_shortcuts(command))
    }

    pub fn bind_leader(&mut self, sequence: &str, command: &str) -> Result<(), Problem> {
        if !is_sequence(sequence) {
            return Err(Problem::BadSequence);
        }
        let standard = Leader::standard();
        let by_default = standard.bindings().get(sequence).map_or("", String::as_str);
        let entries = self.group(LEADER_KEYS)?;
        if command == by_default {
            entries.shift_remove(sequence);
        } else {
            entries.insert(sequence.to_owned(), command.into());
        }
        Ok(())
    }

    pub fn set_leader_keys(&mut self, command: &str, sequence: &str) -> Result<(), Problem> {
        if !sequence.is_empty() && !is_sequence(sequence) {
            return Err(Problem::BadSequence);
        }
        self.release_leader_keys(command)?;
        if sequence.is_empty() {
            Ok(())
        } else {
            self.bind_leader(sequence, command)
        }
    }

    pub fn reset_leader_keys_of(&mut self, command: &str) -> Result<(), Problem> {
        let standard = Leader::standard();
        self.release_leader_keys(command)?;
        for sequence in standard.sequences_of(command) {
            self.bind_leader(sequence, command)?;
        }
        Ok(())
    }

    fn release_leader_keys(&mut self, command: &str) -> Result<(), Problem> {
        let entries = self.group(LEADER_KEYS)?.iter();
        let own: Vec<String> = entries
            .filter(|(_, bound)| bound.as_str() == Some(command))
            .map(|(sequence, _)| sequence.clone())
            .collect();
        let standard = Leader::standard();
        for sequence in &own {
            self.group(LEADER_KEYS)?.shift_remove(sequence);
        }
        for sequence in standard.sequences_of(command) {
            let entries = self.group(LEADER_KEYS)?;
            if !entries.contains_key(sequence) {
                self.bind_leader(sequence, "")?;
            }
        }
        Ok(())
    }

    pub fn reset_leader_keys(&mut self) {
        self.content.insert(LEADER_KEYS.to_owned(), json!({}));
    }

    fn group(&mut self, name: &str) -> Result<&mut Map<String, Value>, Problem> {
        self.content
            .entry(name)
            .or_insert_with(|| json!({}))
            .as_object_mut()
            .ok_or(Problem::NotAGroup)
    }
}

impl<'a> Reader<'a> {
    fn read_leader(&mut self) {
        let Some(written) = self.file.content.get(LEADER) else {
            return;
        };
        let line = self.file.lines.section(LEADER);
        let Some(text) = written.as_str() else {
            self.report(line, LEADER, Problem::NotText);
            return;
        };
        if text.eq_ignore_ascii_case(SPACE) {
            self.keymap.leader.key = Some(DEFAULT_LEADER);
            return;
        }
        let mut keys = text.chars();
        match (keys.next(), keys.next()) {
            (None, _) => self.keymap.leader.key = None,
            (Some(key), None) if !key.is_control() => self.keymap.leader.key = Some(key),
            _ => self.report(line, LEADER, Problem::LeaderIsNotOneKey(text.to_owned())),
        }
    }

    fn read_shortcuts(&mut self) {
        let mut given: BTreeMap<Shortcut, String> = BTreeMap::new();
        for (command, written) in self.entries_of(SHORTCUTS) {
            let line = self.file.lines.entry(SHORTCUTS, command);
            let shortcuts = self.shortcuts_in(line, command, written);
            if !self.is_known(line, command, command) {
                continue;
            }
            let Some(shortcuts) = shortcuts else {
                continue;
            };
            if self.keymap.shortcuts(command) == shortcuts {
                continue;
            }
            for shortcut in &shortcuts {
                if let Some(earlier) = given.insert(shortcut.clone(), command.clone()) {
                    self.report(
                        line,
                        command,
                        Problem::GivenTwice {
                            shortcut: shortcut.to_string(),
                            earlier,
                        },
                    );
                }
            }
            self.keymap.assign(command, shortcuts);
        }
    }

    fn shortcuts_in(
        &mut self,
        line: usize,
        command: &str,
        written: &Value,
    ) -> Option<Vec<Shortcut>> {
        let written = match written {
            Value::Array(several) => several.as_slice(),
            one => std::slice::from_ref(one),
        };
        if written.len() > MAX_SHORTCUTS {
            self.report(line, command, Problem::TooManyShortcuts);
            return None;
        }
        let mut accepted = Vec::new();
        let mut is_mistaken = false;
        for one in written {
            match shortcut_from(one) {
                Ok(Some(shortcut)) if accepted.contains(&shortcut) => {}
                Ok(shortcut) => accepted.extend(shortcut),
                Err(problem) => {
                    is_mistaken = true;
                    self.report(line, command, problem);
                }
            }
        }
        (!is_mistaken || !accepted.is_empty()).then_some(accepted)
    }

    fn read_leader_keys(&mut self) {
        let mut own = Vec::new();
        for (sequence, written) in self.entries_of(LEADER_KEYS) {
            let line = self.file.lines.entry(LEADER_KEYS, sequence);
            let entry = spelled(sequence);
            if !is_sequence(sequence) {
                self.report(line, &entry, Problem::BadSequence);
                continue;
            }
            let Some(command) = written.as_str() else {
                self.report(line, &entry, Problem::NotText);
                continue;
            };
            if command.is_empty() || self.is_known(line, &entry, command) {
                self.keymap.leader.bind(sequence, command);
                own.push((line, sequence, entry));
            }
        }
        for (line, sequence, entry) in own {
            if let Some(problem) = hiding(&self.keymap.leader, sequence) {
                self.report(line, &entry, problem);
            }
        }
    }

    fn entries_of(&mut self, group: &str) -> serde_json::map::Iter<'a> {
        let file = self.file;
        match file.content.get(group) {
            Some(Value::Object(entries)) => entries.iter(),
            None => EMPTY.iter(),
            Some(_) => {
                self.report(file.lines.section(group), group, Problem::NotAGroup);
                EMPTY.iter()
            }
        }
    }

    fn is_known(&mut self, line: usize, entry: &str, command: &str) -> bool {
        if Command::find(command).is_some() || self.commands_of_project.contains(&command) {
            return true;
        }
        if !belongs_to_project(command) {
            self.report(line, entry, Problem::UnknownCommand(command.to_owned()));
        }
        false
    }

    fn report(&mut self, line: usize, entry: &str, problem: Problem) {
        self.mistakes.push(Mistake {
            line,
            entry: entry.to_owned(),
            problem,
        });
    }
}

pub fn defaults_as_file() -> String {
    let shortcuts: Map<String, Value> = COMMANDS
        .iter()
        .map(|command| {
            let texts: Vec<Value> = default_shortcuts(command.id)
                .iter()
                .map(|shortcut| shortcut.to_string().into())
                .collect();
            (command.id.to_owned(), texts.into())
        })
        .collect();
    let leader_keys: Map<String, Value> = Leader::standard()
        .bindings()
        .iter()
        .map(|(sequence, command)| (sequence.clone(), command.as_str().into()))
        .collect();
    let titles: Map<String, Value> = COMMANDS
        .iter()
        .map(|command| (command.id.to_owned(), command.title.into()))
        .collect();
    let content = json!({
        LEADER: SPACE,
        SHORTCUTS: shortcuts,
        LEADER_KEYS: leader_keys,
        COMMAND_TITLES: titles,
    });
    format!("{content:#}\n")
}

fn unreadable(error: &serde_json::Error) -> KeymapError {
    let message = error.to_string();
    let reason = message
        .split_once(" at line ")
        .map_or(message.as_str(), |(reason, _)| reason);
    KeymapError::Unreadable {
        line: error.line().max(1),
        reason: reason.to_owned(),
    }
}

fn shortcut_from(written: &Value) -> Result<Option<Shortcut>, Problem> {
    let text = written.as_str().ok_or(Problem::NotText)?;
    if text.is_empty() {
        return Ok(None);
    }
    let shortcut: Shortcut = text
        .parse()
        .map_err(|_| Problem::NotAKey(text.to_owned()))?;
    match shortcut.strokes().first() {
        Some(first) if first.replaces_typing() => Err(Problem::NeededForTyping(text.to_owned())),
        _ => Ok(Some(shortcut)),
    }
}

fn release(written: &mut Value, shortcuts: &[Shortcut]) {
    let is_released = |one: &Value| {
        one.as_str()
            .and_then(|text| text.parse().ok())
            .is_some_and(|shortcut| shortcuts.contains(&shortcut))
    };
    if is_released(written) {
        *written = json!([]);
    } else if let Value::Array(several) = written {
        several.retain(|one| !is_released(one));
    }
}

fn is_sequence(sequence: &str) -> bool {
    let length = sequence.chars().take(MAX_SEQUENCE + 1).count();
    (1..=MAX_SEQUENCE).contains(&length) && !sequence.chars().any(char::is_control)
}

fn hiding(leader: &Leader, sequence: &str) -> Option<Problem> {
    let bindings = leader.bindings();
    if !bindings.contains_key(sequence) {
        return None;
    }
    let shorter = sequence
        .char_indices()
        .skip(1)
        .map(|(end, _)| &sequence[..end])
        .find(|shorter| bindings.contains_key(*shorter));
    if let Some(shorter) = shorter {
        return Some(Problem::Unreachable(spelled(shorter)));
    }
    let longer = bindings.range(sequence.to_owned()..).nth(1);
    longer
        .is_some_and(|(longer, _)| longer.starts_with(sequence))
        .then_some(Problem::HidesLonger)
}
