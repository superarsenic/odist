use crate::hints::Hint;
use crate::leader::Leader;
use crate::list::COMMANDS;
use crate::press::KeyPress;
use crate::shortcut::{Modifiers, Shortcut, Stroke};
use crate::system::System;
use crate::{Command, Key};

const HELD: &str = match System::CURRENT {
    System::Mac => "Cmd, Ctrl or Option",
    System::Other => "Ctrl or Alt",
};
const BETWEEN_KEYS: &str = " · ";

#[derive(Clone, Debug, PartialEq, Eq)]
struct Bound {
    command: String,
    shortcuts: Vec<Shortcut>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keymap {
    bound: Vec<Bound>,
    pub leader: Leader,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Found {
    pub commands: Vec<String>,
    pub continues: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CannotAssign {
    #[error("Use a key together with {HELD}, or a function key")]
    NeedsModifier,
    #[error("Already used by “{}”", title_of(.0))]
    UsedBy(String),
}

impl Default for Keymap {
    fn default() -> Self {
        Self::of_system(System::CURRENT)
    }
}

impl Keymap {
    pub(crate) fn with_shortcuts(of: impl Fn(&Command) -> Vec<Shortcut>) -> Self {
        Self {
            bound: COMMANDS
                .iter()
                .map(|command| Bound {
                    command: command.id.to_owned(),
                    shortcuts: of(command),
                })
                .collect(),
            leader: Leader::standard(),
        }
    }

    pub fn shortcuts(&self, command: &str) -> &[Shortcut] {
        self.bound
            .iter()
            .find(|bound| bound.command == command)
            .map_or(&[], |bound| &bound.shortcuts)
    }

    pub fn assign(&mut self, command: &str, shortcuts: Vec<Shortcut>) {
        for bound in &mut self.bound {
            bound.shortcuts.retain(|used| !shortcuts.contains(used));
        }
        match self.bound.iter_mut().find(|bound| bound.command == command) {
            Some(bound) => bound.shortcuts = shortcuts,
            None => self.bound.push(Bound {
                command: command.to_owned(),
                shortcuts,
            }),
        }
    }

    pub fn stroke_for(&self, command: &str, press: &KeyPress) -> Result<Stroke, CannotAssign> {
        let stroke = Stroke {
            modifiers: press.modifiers,
            key: press.key,
        };
        let held = Modifiers {
            shift: false,
            ..stroke.modifiers
        };
        if held == Modifiers::NONE && !matches!(stroke.key, Key::Function(_)) {
            return Err(CannotAssign::NeedsModifier);
        }
        match self
            .find(&[press.strokes()])
            .commands
            .iter()
            .find(|user| *user != command)
        {
            Some(user) => Err(CannotAssign::UsedBy(user.clone())),
            None => Ok(stroke),
        }
    }

    pub fn keys_of(&self, command: &str, uses_vim: bool) -> String {
        let shortcut = self.shortcuts(command).first().map(ToString::to_string);
        let leader = uses_vim.then(|| self.leader.keys_of(command)).flatten();
        let keys: Vec<String> = shortcut.into_iter().chain(leader).collect();
        keys.join(BETWEEN_KEYS)
    }

    pub(crate) fn find(&self, pressed: &[Vec<Stroke>]) -> Found {
        let mut found = Found::default();
        let mut best = usize::MAX;
        for (command, shortcut) in self.all() {
            let Some(rank) = rank(shortcut, pressed) else {
                continue;
            };
            if shortcut.strokes().len() > pressed.len() {
                found.continues = true;
                continue;
            }
            if rank < best {
                best = rank;
                found.commands.clear();
            }
            if rank == best {
                found.commands.push(command.to_owned());
            }
        }
        found
    }

    pub(crate) fn hints(&self, pressed: &[Vec<Stroke>]) -> Vec<Hint> {
        let mut hints: Vec<Hint> = Vec::new();
        for (command, shortcut) in self.all() {
            if rank(shortcut, pressed).is_none() {
                continue;
            }
            let Some((next, rest)) = shortcut.strokes()[pressed.len()..].split_first() else {
                continue;
            };
            let keys = next.to_string();
            if hints.iter().any(|hint| hint.keys == keys) {
                continue;
            }
            hints.push(if rest.is_empty() {
                Hint::for_command(keys, command)
            } else {
                Hint::for_group(keys, "more")
            });
        }
        hints
    }

    fn all(&self) -> impl Iterator<Item = (&str, &Shortcut)> {
        self.bound.iter().flat_map(|bound| {
            bound
                .shortcuts
                .iter()
                .map(|shortcut| (bound.command.as_str(), shortcut))
        })
    }
}

pub fn default_shortcuts(command: &str) -> Vec<Shortcut> {
    Command::find(command).map_or_else(Vec::new, |command| {
        command.default_shortcuts_on(System::CURRENT)
    })
}

fn rank(shortcut: &Shortcut, pressed: &[Vec<Stroke>]) -> Option<usize> {
    let strokes = shortcut.strokes();
    if strokes.len() < pressed.len() {
        return None;
    }
    strokes
        .iter()
        .zip(pressed)
        .map(|(wanted, meanings)| meanings.iter().position(|stroke| stroke == wanted))
        .sum()
}

fn title_of(command: &str) -> &str {
    Command::find(command).map_or(command, |command| command.title)
}
