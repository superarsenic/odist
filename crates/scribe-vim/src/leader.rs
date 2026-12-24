use crate::hints::Hint;
use std::collections::BTreeMap;

const UNNAMED_GROUP: &str = "more";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LeaderStep {
    Run(String),
    Waiting,
    Unknown,
}

#[derive(Clone, Debug, Default)]
pub struct Leader {
    pub key: Option<char>,
    bindings: BTreeMap<String, String>,
    groups: BTreeMap<String, String>,
}

impl Leader {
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

    pub fn name_group(&mut self, sequence: &str, label: &str) {
        self.groups.insert(sequence.to_owned(), label.to_owned());
    }

    pub fn clear(&mut self) {
        self.bindings.clear();
        self.groups.clear();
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
        let mut hints: Vec<Hint> = Vec::new();
        for (sequence, command) in self.starting_with(prefix) {
            let mut rest = sequence[prefix.len()..].chars();
            let Some(key) = rest.next().map(String::from) else {
                continue;
            };
            if hints.last().is_some_and(|hint| hint.keys == key) {
                continue;
            }
            let mut hint = Hint {
                keys: key,
                ..Hint::default()
            };
            if rest.as_str().is_empty() {
                hint.command = Some(command.clone());
            } else {
                hint.group = true;
                hint.label = self
                    .groups
                    .get(&[prefix, &hint.keys].concat())
                    .map_or(UNNAMED_GROUP, String::as_str)
                    .to_owned();
            }
            hints.push(hint);
        }
        hints
    }

    fn starting_with(&self, prefix: &str) -> impl Iterator<Item = (&String, &String)> {
        self.bindings
            .range(prefix.to_owned()..)
            .take_while(move |(sequence, _)| sequence.starts_with(prefix))
    }
}
