use super::family::StyleKind;
use super::json::read_paragraph_changes;
use super::paragraph::ParagraphStyleKind;
use super::{ParagraphChanges, ParagraphLook, Styles};
use crate::StyleRef;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

const FAMILIES: [(&str, &str, &str); 4] = [
    ("styles", "paragraphStyle/", "style"),
    ("characterStyles", "characterStyle/", "style"),
    ("boxStyles", "boxStyle/", "style"),
    ("tableStyles", "tableStyle/", "id"),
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

impl Styles {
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

    pub fn from_text_of_page_setup(page_setup: &Value) -> Self {
        let mut text = json!({
            "spaceAfter": page_setup["paragraphSpacing"],
            "alignment": page_setup["bodyAlignment"],
        });
        for (name, value) in page_setup.as_object().into_iter().flatten() {
            if !["spaceAfter", "alignment", "columns"].contains(&&**name) {
                text[name] = value.clone();
            }
        }
        let read = read_paragraph_changes(&text);
        let usual = ParagraphLook::default();
        let changes = ParagraphChanges {
            font_family: read.font_family.filter(|font| *font != usual.font_family),
            font_size: read.font_size.filter(|size| *size != usual.font_size),
            line_spacing: read
                .line_spacing
                .filter(|spacing| *spacing != usual.line_spacing),
            space_after: read.space_after.filter(|space| *space != usual.space_after),
            alignment: read
                .alignment
                .filter(|alignment| *alignment != usual.alignment),
            ..read
        };
        let mut styles = Self::default();
        let changes = ParagraphStyleKind::within_limits(changes);
        styles.paragraphs.set_changes(StyleRef::Body, changes);
        styles
    }
}
