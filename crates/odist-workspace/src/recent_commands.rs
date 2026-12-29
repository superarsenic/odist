use crate::ComputerSettings;
use serde_json::Value;

pub(crate) const RECENT_COMMANDS: &str = "interface/recentCommands";

const MOST_REMEMBERED: usize = 5;

impl ComputerSettings {
    pub fn recent_commands(&self) -> Vec<String> {
        let kept = self.get(RECENT_COMMANDS);
        let kept = kept.as_ref().and_then(Value::as_array).into_iter();
        let ids = kept.flatten().filter_map(Value::as_str);
        ids.take(MOST_REMEMBERED).map(str::to_owned).collect()
    }

    pub fn remember_command(&self, id: &str) {
        let mut ids = self.recent_commands();
        ids.retain(|known| known != id);
        ids.insert(0, id.to_owned());
        ids.truncate(MOST_REMEMBERED);
        self.set(RECENT_COMMANDS, ids.into());
    }
}
