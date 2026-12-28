use super::Keys;
use odist_commands::{Category, Command, Hint, KeymapFile};
use odist_vim::Mappings;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnCommand {
    pub id: String,
    pub title: String,
    pub category: Category,
}

impl Keys {
    pub fn own_commands(&self) -> &[OwnCommand] {
        &self.own
    }

    pub fn use_file(&mut self, file: KeymapFile) {
        self.file = file;
        self.renew_keymap();
    }

    pub fn use_mappings(&mut self, text: String) {
        self.mappings_text = text;
        self.renew_keymap();
    }

    pub fn use_own_commands(&mut self, own: Vec<OwnCommand>) {
        if self.own != own {
            self.own = own;
            self.renew_keymap();
        }
    }

    pub fn title_of(&self, id: &str) -> Option<&str> {
        let known = Command::find(id).map(|command| command.title);
        known.or_else(|| Some(self.own(id)?.title.as_str()))
    }

    pub fn name_own_commands(&self, hints: &mut [Hint]) {
        for hint in hints {
            let own = hint.command.as_deref().and_then(|id| self.own(id));
            if let Some(own) = own {
                hint.label.clone_from(&own.title);
                hint.section = own.category.title();
            }
        }
    }

    fn own(&self, id: &str) -> Option<&OwnCommand> {
        self.own.iter().find(|own| own.id == id)
    }

    fn renew_keymap(&mut self) {
        let own: Vec<&str> = self.own.iter().map(|own| own.id.as_str()).collect();
        let mut keymap = self.file.keymap(&own).0;
        let (mappings, _) = Mappings::read(&self.mappings_text, keymap.leader.key);
        keymap.leader.key = mappings.leader().or(keymap.leader.key);
        self.keymap = Arc::new(keymap);
        self.mappings = Arc::new(mappings);
    }
}
