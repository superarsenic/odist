use super::builder::Builder;
use crate::{Document, Selection, Transaction};
use serde_json::Value;

const WORD_GOAL: &str = "wordGoal";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct WordGoal(u32);

impl WordGoal {
    pub const MOST: u32 = 10_000_000;

    pub fn new(words: u32) -> Option<Self> {
        (words > 0).then(|| Self(words.min(Self::MOST)))
    }

    pub const fn words(self) -> u32 {
        self.0
    }

    pub fn from_json(value: &Value) -> Option<Self> {
        let words = value.as_u64()?;
        Self::new(u32::try_from(words).unwrap_or(Self::MOST))
    }

    pub fn to_json(self) -> Value {
        self.0.into()
    }

    pub fn of(document: &Document) -> Option<Self> {
        document.details().get(WORD_GOAL).and_then(Self::from_json)
    }
}

pub fn set_word_goal(
    document: &Document,
    selection: Selection,
    goal: Option<WordGoal>,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    if WordGoal::of(document) != goal {
        builder.set_detail(WORD_GOAL, goal.map(WordGoal::to_json));
    }
    builder.finish_keeping_selection()
}
