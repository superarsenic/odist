use super::Styles;
use crate::Id;
use serde_json::{Map, Value};
use std::collections::BTreeMap;

const CUSTOM: &str = "custom:";
const BLOCKS: &str = "blockStyle/";
const FAMILIES: [(&str, &str, &str); 5] = [
    ("styles", "paragraphStyle/", "style"),
    ("characterStyles", "characterStyle/", "style"),
    ("boxStyles", "boxStyle/", "style"),
    ("tableStyles", "tableStyle/", "id"),
    ("blockStyles", BLOCKS, "id"),
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StyleSettings {
    pub settings: BTreeMap<String, Value>,
    pub unreadable: usize,
}

impl StyleSettings {
    pub fn of(styles: &Value) -> Self {
        let mut split = Self::default();
        for (list, prefix, name) in FAMILIES {
            for entry in styles[list].as_array().into_iter().flatten() {
                let mut entry = entry.clone();
                let key = entry.as_object_mut().and_then(|entry| entry.remove(name));
                match key.as_ref().and_then(Value::as_str) {
                    Some(key) if !key.is_empty() => {
                        split.settings.insert(format!("{prefix}{key}"), entry);
                    }
                    _ => split.unreadable += 1,
                }
            }
        }
        split
    }
}

fn is_own(setting: &str) -> bool {
    let name = setting.split_once('/').map_or(setting, |(_, name)| name);
    let id = name.strip_prefix(CUSTOM).unwrap_or(name);
    setting.starts_with(BLOCKS) || Id::parse(id).is_some()
}

impl Styles {
    #[must_use]
    pub fn with_own_styles_of(&self, other: &Self) -> Self {
        let mut own = other.to_settings();
        own.retain(|setting, _| is_own(setting));
        own.extend(self.to_settings());
        Self::from_settings(&own)
    }

    pub fn to_settings(&self) -> BTreeMap<String, Value> {
        StyleSettings::of(&self.to_json()).settings
    }

    pub fn from_settings<'a>(settings: impl IntoIterator<Item = (&'a String, &'a Value)>) -> Self {
        let mut lists = FAMILIES.map(|(list, ..)| (list.to_owned(), Vec::new()));
        for (key, value) in settings {
            for ((_, prefix, name), (_, list)) in FAMILIES.iter().zip(&mut lists) {
                if let (Some(key), Value::Object(entry)) = (key.strip_prefix(prefix), value) {
                    let mut entry = entry.clone();
                    entry.insert((*name).to_owned(), key.into());
                    list.push(Value::from(entry));
                }
            }
        }
        let lists = lists.into_iter();
        let styles: Map<String, Value> = lists.map(|(name, list)| (name, list.into())).collect();
        Self::from_json(&styles.into())
    }
}
