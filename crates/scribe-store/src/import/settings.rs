use super::LeftOut;
use super::reading::SettingsOfFile;
use crate::project_text::Settings;
use scribe_core::style::{StyleSettings, Styles};
use serde_json::Value;
use std::collections::BTreeMap;

const PAGE_SETUP: &str = "pageSetup";
const STYLES: &str = "styles";
const STATE_PREFIX: &str = "state.";

#[derive(Default)]
pub(super) struct ConvertedSettings {
    pub(super) settings: Settings,
    pub(super) state: BTreeMap<String, String>,
    pub(super) left_out: Vec<LeftOut>,
}

fn object(text: &str) -> Option<Value> {
    serde_json::from_str(text).ok().filter(Value::is_object)
}

pub(super) fn converted(former: SettingsOfFile, left_out: Vec<LeftOut>) -> ConvertedSettings {
    let mut converted = ConvertedSettings {
        left_out,
        ..ConvertedSettings::default()
    };
    let has_styles = former.iter().any(|(key, _)| key == STYLES);
    for (key, text) in former {
        if key.starts_with(STATE_PREFIX) {
            converted.state.insert(key, text);
            continue;
        }
        if text.is_empty() {
            continue;
        }
        let value = match &*key {
            PAGE_SETUP | STYLES => object(&text),
            _ => Some(text.into()),
        };
        match value {
            None => converted.left_out.push(LeftOut::Setting(key)),
            Some(styles) if key == STYLES => {
                let split = StyleSettings::of(&styles);
                converted.settings.extend(split.settings);
                if split.unreadable > 0 {
                    converted.left_out.push(LeftOut::Styles(split.unreadable));
                }
            }
            Some(value) => {
                converted.settings.insert(key, value);
            }
        }
    }
    if let Some(page_setup) = converted.settings.get(PAGE_SETUP).filter(|_| !has_styles) {
        let styles = Styles::from_text_of_page_setup(page_setup);
        converted.settings.extend(styles.to_settings());
    }
    converted
}
