use gpui::{Action, KeyBinding, SharedString};

#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = scribe, no_json)]
pub struct Run {
    pub command: SharedString,
}

impl Run {
    pub fn new(command: &'static str) -> Self {
        Self {
            command: command.into(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Command {
    pub id: &'static str,
    pub title: &'static str,
    pub category: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortcut {
    pub keys: &'static str,
    pub command: &'static str,
    pub context: &'static str,
}

impl Shortcut {
    pub fn binding(&self) -> KeyBinding {
        KeyBinding::new(self.keys, Run::new(self.command), Some(self.context))
    }
}
