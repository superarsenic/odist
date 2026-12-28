use crate::groups::LEADER_GROUPS;
use crate::hints::Hint;
use crate::list::COMMANDS;
use std::collections::BTreeMap;

pub const DEFAULT_LEADER: char = ' ';
const UNNAMED_GROUP: &str = "more";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LeaderStep {
    Run(String),
    Waiting,
    Unknown,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Leader {
    pub key: Option<char>,
    bindings: BTreeMap<String, String>,
    groups: BTreeMap<String, String>,
}

impl Leader {
    pub fn standard() -> Self {
        let mut leader = Self {
            key: Some(DEFAULT_LEADER),
            ..Self::default()
        };
        for command in COMMANDS {
            leader.bind(command.leader, command.id);
        }
        for group in LEADER_GROUPS {
            leader.name_group(group.sequence, group.label);
        }
        leader
    }

    pub fn bind(&mut self, sequence: &str, command: &str) {
        if sequence.is_empty() {
            return;
        }
        if command.is_empty() {
            self.bindings.remove(sequence);
        } else {
            self.bindings
                .insert(sequence.to_owned(), command.to_owned());
        }
    }

    pub fn sequences_of(&self, command: &str) -> Vec<&str> {
        let bound = self.bindings.iter();
        let mut sequences: Vec<&str> = bound
            .filter(|(_, bound)| *bound == command)
            .map(|(sequence, _)| sequence.as_str())
            .collect();
        sequences.sort_by_key(|sequence| sequence.chars().count());
        sequences
    }

    pub fn may_bind(&self, sequence: &str, command: &str) -> Result<(), String> {
        let mut others = self.bindings.iter().filter(|(_, bound)| *bound != command);
        let user = others.find(|(other, _)| {
            !sequence.is_empty() && (other.starts_with(sequence) || sequence.starts_with(*other))
        });
        user.map_or(Ok(()), |(_, user)| Err(user.clone()))
    }

    pub fn name_group(&mut self, sequence: &str, label: &str) {
        self.groups.insert(sequence.to_owned(), label.to_owned());
    }

    pub fn bindings(&self) -> &BTreeMap<String, String> {
        &self.bindings
    }

    pub fn step(&self, sequence: &str) -> LeaderStep {
        if let Some(command) = self.bindings.get(sequence) {
            LeaderStep::Run(command.clone())
        } else if self.starting_with(sequence).next().is_some() {
            LeaderStep::Waiting
        } else {
            LeaderStep::Unknown
        }
    }

    pub fn hints(&self, prefix: &str) -> Vec<Hint> {
        let mut hints = Vec::new();
        let mut shown = None;
        for (sequence, command) in self.starting_with(prefix) {
            let mut rest = sequence[prefix.len()..].chars();
            let Some(key) = rest.next() else {
                continue;
            };
            if shown.replace(key) == Some(key) {
                continue;
            }
            let keys = key.to_string();
            hints.push(if rest.as_str().is_empty() {
                Hint::for_command(keys, command)
            } else {
                let name = self.groups.get(&[prefix, &keys].concat());
                Hint::for_group(keys, name.map_or(UNNAMED_GROUP, String::as_str))
            });
        }
        hints
    }

    pub fn keys_of(&self, command: &str) -> Option<String> {
        let leader = self.key?;
        let (sequence, _) = self
            .bindings
            .iter()
            .filter(|(_, bound)| *bound == command)
            .min_by_key(|(sequence, _)| sequence.chars().count())?;
        Some(spelled(&format!("{leader}{sequence}")))
    }

    fn starting_with(&self, prefix: &str) -> impl Iterator<Item = (&String, &String)> {
        self.bindings
            .range(prefix.to_owned()..)
            .take_while(move |(sequence, _)| sequence.starts_with(prefix))
    }
}

pub fn spelled(sequence: &str) -> String {
    let keys: Vec<String> = sequence
        .chars()
        .map(|key| match key {
            ' ' => "Space".to_owned(),
            _ => key.to_string(),
        })
        .collect();
    keys.join(" ")
}
