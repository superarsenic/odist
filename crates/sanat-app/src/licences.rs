use gpui::{App, Global, SharedString};
use serde_json::Value;
use std::sync::Arc;

const OF_THIS_BUILD: &str = include_str!(concat!(env!("OUT_DIR"), "/licences.json"));
const BETWEEN_TEXTS: &str = "\n\n———\n\n";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub title: SharedString,
    pub licence: SharedString,
    texts: Vec<usize>,
}

impl Part {
    pub fn fits(&self, wanted: &str) -> bool {
        let wanted = wanted.trim().to_lowercase();
        let has = |text: &SharedString| text.to_lowercase().contains(&wanted);
        has(&self.title) || has(&self.licence)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Licences {
    parts: Vec<Part>,
    texts: Vec<String>,
}

fn part_from(part: &Value, count: usize) -> Option<Part> {
    let text = |name: &str| part.get(name)?.as_str();
    let title = format!("{} {}", text("name")?, text("version")?);
    let numbers = part.get("texts")?.as_array()?.iter();
    let numbers = numbers.map(|number| usize::try_from(number.as_u64()?).ok());
    let texts = numbers.collect::<Option<Vec<usize>>>()?;
    let is_complete = !texts.is_empty() && texts.iter().all(|number| *number < count);
    is_complete.then_some(Part {
        title: title.trim().to_owned().into(),
        licence: text("licence")?.to_owned().into(),
        texts,
    })
}

impl Licences {
    pub fn from_json(json: &str) -> Option<Self> {
        let value: Value = serde_json::from_str(json).ok()?;
        let texts = value.get("texts")?.as_array()?.iter();
        let texts = texts.map(|text| text.as_str().map(str::to_owned));
        let texts = texts.collect::<Option<Vec<String>>>()?;
        let parts = value.get("parts")?.as_array()?.iter();
        let parts = parts.map(|part| part_from(part, texts.len()));
        Some(Self {
            parts: parts.collect::<Option<_>>()?,
            texts,
        })
    }

    pub fn parts(&self) -> &[Part] {
        &self.parts
    }

    pub fn text_of(&self, part: &Part) -> String {
        let texts = part
            .texts
            .iter()
            .filter_map(|number| self.texts.get(*number));
        texts.cloned().collect::<Vec<_>>().join(BETWEEN_TEXTS)
    }
}

struct Used(Arc<Licences>);

impl Global for Used {}

pub fn use_licences(licences: Licences, cx: &mut App) {
    cx.set_global(Used(Arc::new(licences)));
}

pub fn licences(cx: &mut App) -> Arc<Licences> {
    if let Some(used) = cx.try_global::<Used>() {
        return used.0.clone();
    }
    use_licences(Licences::from_json(OF_THIS_BUILD).unwrap_or_default(), cx);
    cx.global::<Used>().0.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    const JSON: &str = r#"{"parts": [
        {"name": "ropes", "version": "1.2", "kind": "crate", "licence": "MIT", "texts": [1, 0]},
        {"name": "Serif", "version": "", "kind": "font", "licence": "OFL-1.1", "texts": [0]}
    ], "texts": ["first", "second"]}"#;

    #[test]
    fn parts_are_read_with_their_texts() {
        let licences = Licences::from_json(JSON).unwrap();
        let titles: Vec<_> = licences.parts().iter().map(|part| &part.title).collect();
        assert_eq!(titles, ["ropes 1.2", "Serif"]);
        let text = licences.text_of(&licences.parts()[0]);
        assert!(text.starts_with("second\n") && text.ends_with("\nfirst"));
    }

    #[test]
    fn a_part_is_found_by_its_name_and_its_licence() {
        let licences = Licences::from_json(JSON).unwrap();
        let found = |wanted: &str| {
            let parts = licences.parts().iter();
            parts.filter(|part| part.fits(wanted)).count()
        };
        assert_eq!(found(""), 2);
        assert_eq!(found(" ROPE"), 1);
        assert_eq!(found("ofl"), 1);
        assert_eq!(found("other"), 0);
    }

    #[test]
    fn a_part_without_its_text_is_never_passed_over_in_silence() {
        let missing = JSON.replace("[1, 0]", "[2]");
        assert_eq!(Licences::from_json(&missing), None);
        let empty = JSON.replace("[1, 0]", "[]");
        assert_eq!(Licences::from_json(&empty), None);
    }

    #[test]
    fn what_this_build_holds_can_be_read() {
        assert!(Licences::from_json(OF_THIS_BUILD).is_some());
    }
}
