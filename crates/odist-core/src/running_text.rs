use crate::PageNumberPosition;
use serde_json::{Map, Value, json};
use std::sync::Arc;

pub const LONGEST_RUNNING_TEXT: usize = 200;
const PLACES: usize = PageNumberPosition::ALL.len();
const OWN: &str = "text";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum RunningText {
    #[default]
    Nothing,
    Project,
    Chapter,
    Own(Arc<str>),
}

impl RunningText {
    pub fn own(text: &str) -> Self {
        let is_kept = |letter: &char| !letter.is_control();
        let text: String = text
            .chars()
            .filter(is_kept)
            .take(LONGEST_RUNNING_TEXT)
            .collect();
        Self::Own(text.into())
    }

    fn to_json(&self) -> Option<Value> {
        match self {
            Self::Nothing => None,
            Self::Project => Some("project".into()),
            Self::Chapter => Some("chapter".into()),
            Self::Own(text) => Some(json!({ OWN: &**text })),
        }
    }

    fn from_json(value: &Value) -> Self {
        match value.as_str() {
            Some("project") => Self::Project,
            Some("chapter") => Self::Chapter,
            _ => value[OWN].as_str().map_or(Self::Nothing, Self::own),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunningTexts([RunningText; PLACES]);

impl RunningTexts {
    pub fn at(&self, place: PageNumberPosition) -> &RunningText {
        &self.0[place as usize]
    }

    pub fn put(&mut self, place: PageNumberPosition, text: RunningText) {
        self.0[place as usize] = text;
    }

    pub fn to_json(&self) -> Value {
        let texts = PageNumberPosition::ALL.into_iter().filter_map(|place| {
            let text = self.at(place).to_json()?;
            Some((place.name().to_owned(), text))
        });
        Value::Object(texts.collect::<Map<_, _>>())
    }

    pub fn from_json(value: &Value) -> Self {
        let mut texts = Self::default();
        for place in PageNumberPosition::ALL {
            texts.put(place, RunningText::from_json(&value[place.name()]));
        }
        texts
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunningNames {
    pub project: Arc<str>,
    pub chapter: Arc<str>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct PageKind {
    pub is_left: bool,
    pub opens_chapter: bool,
    pub opens_book: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunningPart {
    Text(Arc<str>),
    Number,
}

impl RunningTexts {
    #[must_use]
    pub fn mirrored(&self) -> Self {
        let mut mirrored = Self::default();
        for place in PageNumberPosition::ALL {
            mirrored.put(place.mirrored(), self.at(place).clone());
        }
        mirrored
    }
}
