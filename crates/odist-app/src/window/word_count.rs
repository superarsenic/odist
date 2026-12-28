use crate::editor::EditorView;
use gpui::{AppContext, Context, Entity, EntityId, Task};
use odist_core::edit::WordGoal;
use odist_core::{Document, Selection};
use odist_search::{TextCounter, TextCounts};
use std::time::Duration;

const PAUSE_BETWEEN_COUNTS: Duration = Duration::from_millis(200);
const DIGITS_IN_GROUP: usize = 3;

#[derive(Clone, PartialEq)]
struct Counted {
    view: EntityId,
    revision: u64,
    selection: Selection,
}

type Counts = (TextCounts, Option<TextCounts>, Option<WordGoal>);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CountText {
    pub summary: String,
    pub details: Vec<String>,
}

#[derive(Default)]
pub struct WordCount {
    counter: TextCounter,
    shown: Option<Counts>,
    counted: Option<Counted>,
    counting: Option<Task<()>>,
}

impl WordCount {
    pub fn follow(&mut self, view: &Entity<EditorView>, cx: &mut Context<Self>) {
        let page = view.read(cx).page();
        let wanted = Counted {
            view: view.entity_id(),
            revision: page.revision(),
            selection: page.selection(),
        };
        if self.counted.as_ref() == Some(&wanted) {
            return;
        }
        let is_other = self.counted.as_ref().map(|counted| counted.view) != Some(wanted.view);
        if self.counting.is_some() && !is_other {
            return;
        }
        if is_other {
            self.shown = None;
        }
        let document = page.document().clone();
        let selection = wanted.selection;
        self.counted = Some(wanted);
        let mut counter = std::mem::take(&mut self.counter);
        let view = view.downgrade();
        self.counting = Some(cx.spawn(async move |count, cx| {
            let counting = cx.background_spawn(async move {
                let counts = counts_of(&mut counter, &document, selection);
                (counter, counts)
            });
            let (counter, counts) = counting.await;
            let _ = count.update(cx, |count, cx| {
                count.counter = counter;
                if count.shown != Some(counts) {
                    count.shown = Some(counts);
                    cx.notify();
                }
            });
            cx.background_executor().timer(PAUSE_BETWEEN_COUNTS).await;
            let _ = count.update(cx, |count, cx| {
                count.counting = None;
                if let Some(view) = view.upgrade() {
                    count.follow(&view, cx);
                }
            });
        }));
    }

    pub fn text(&self) -> Option<CountText> {
        self.shown.map(|(all, selected, goal)| CountText {
            summary: summary(all, selected, goal),
            details: details(all, selected),
        })
    }

    pub fn words(&self) -> Option<usize> {
        self.shown.map(|(all, _, _)| all.words)
    }
}

fn details(all: TextCounts, selected: Option<TextCounts>) -> Vec<String> {
    let counts = selected.unwrap_or(all);
    let heading = selected.map(|_| "Selected text".to_owned());
    let lines = [
        format!("Words: {}", grouped(counts.words)),
        format!("Characters: {}", grouped(counts.characters)),
        format!("Paragraphs: {}", grouped(counts.paragraphs)),
    ];
    heading.into_iter().chain(lines).collect()
}

fn summary(all: TextCounts, selected: Option<TextCounts>, goal: Option<WordGoal>) -> String {
    match selected {
        None => words_towards(all.words, goal),
        Some(selected) => format!(
            "{} of {} words",
            grouped(selected.words),
            grouped(all.words)
        ),
    }
}

pub fn words_towards(words: usize, goal: Option<WordGoal>) -> String {
    match goal {
        Some(goal) => format!("{} of {} words", grouped(words), written(goal)),
        None if words == 1 => "1 word".into(),
        None => format!("{} words", grouped(words)),
    }
}

fn written(goal: WordGoal) -> String {
    grouped(goal.words() as usize)
}

fn counts_of(counter: &mut TextCounter, document: &Document, selection: Selection) -> Counts {
    let all = counter.count(document);
    let selected = (!selection.is_empty()).then(|| counter.count_selection(document, selection));
    (all, selected, WordGoal::of(document))
}

pub fn grouped(number: usize) -> String {
    let digits = number.to_string();
    let first = digits.len() % DIGITS_IN_GROUP;
    let (start, rest) = digits.split_at(first);
    let groups = rest.as_bytes().chunks(DIGITS_IN_GROUP);
    let groups = groups.map(|group| String::from_utf8_lossy(group).into_owned());
    let start = (!start.is_empty()).then(|| start.to_owned());
    start
        .into_iter()
        .chain(groups)
        .collect::<Vec<_>>()
        .join(",")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_numbers_are_grouped() {
        for (number, expected) in [
            (0, "0"),
            (999, "999"),
            (1000, "1,000"),
            (200_013, "200,013"),
            (1_000_000, "1,000,000"),
        ] {
            assert_eq!(grouped(number), expected);
        }
    }
}
