#![forbid(unsafe_code)]

use scribe_core::edit;
use scribe_core::{Document, DocumentParts, History, Id, Node, Position, Selection, Text};
use scribe_search::{DocumentSearcher, Options, Pattern, SearchError, TextCounter};
use std::error::Error;
use std::time::{Duration, Instant};

const PARAGRAPHS: usize = 10_000;
const REPETITIONS: usize = 200;
const WHOLE_CHAPTER: usize = 15;
const SENTENCE: &str = "The lighthouse keeper counted the ships, as she did every evening. ";
const LONG_PARAGRAPH: usize = 105_000;
const SLOW_PATTERNS: [&str; 5] = [
    r"(?=.*z)(.)\1",
    r"(.*)(.*)\1\2z",
    r"(?=.*z)(?=.*y)(.)\1",
    r"(a|a)*b\b(?=c)",
    r"(\w+\s?)+(?=!)",
];

type Failure = Box<dyn Error>;

fn main() -> Result<(), Failure> {
    let nodes = (0..PARAGRAPHS)
        .map(|_| Node::paragraph(Text::plain(&SENTENCE.repeat(4))))
        .collect();
    let document = Document::from_parts(DocumentParts::in_order(Id::generate(), nodes))?;
    let words = pattern("keeper", false)?;
    let expression = pattern(r"\b(\w)\w*\1\b", true)?;

    measure("searching the chapter", WHOLE_CHAPTER, || {
        let mut searcher = searcher(&words);
        timed(|| found_in(&mut searcher, &document))
    })?;
    measure("counting the chapter", WHOLE_CHAPTER, || {
        timed(|| counted(TextCounter::default().count(&document).words))
    })?;
    after_edits("a typed letter", "x", &document, &words)?;
    after_edits("a typed letter, expression", "x", &document, &expression)?;
    after_edits("Enter", "\n", &document, &words)?;
    slow_patterns()
}

fn pattern(source: &str, regular_expression: bool) -> Result<Pattern, SearchError> {
    let options = Options {
        regular_expression,
        ..Options::default()
    };
    Pattern::compile(source, options)
}

fn searcher(pattern: &Pattern) -> DocumentSearcher {
    let mut searcher = DocumentSearcher::default();
    searcher.set_pattern(Some(pattern.clone()));
    searcher
}

fn found_in(searcher: &mut DocumentSearcher, document: &Document) -> Result<(), Failure> {
    searcher.update(document)?;
    counted(searcher.count())
}

fn counted(count: usize) -> Result<(), Failure> {
    if count == 0 {
        return Err("nothing was found or counted".into());
    }
    Ok(())
}

fn after_edits(
    name: &str,
    typed: &str,
    document: &Document,
    pattern: &Pattern,
) -> Result<(), Failure> {
    let middle = document
        .block_at(PARAGRAPHS / 2)
        .ok_or("the chapter is too short")?;
    let caret = Selection::at(Position::new(middle.id, 30));
    let mut history = History::new(document.clone(), Id::generate(), Id::generate());
    let mut searcher = searcher(pattern);
    let mut counter = TextCounter::default();
    searcher.update(document)?;
    counter.count(document);
    let mut searches = Vec::new();
    let mut counts = Vec::new();
    for _ in 0..REPETITIONS {
        let edit = edit::insert_text(history.document(), caret, typed);
        let entry = history.commit(edit)?.ok_or("nothing was changed")?;
        let document = history.document();
        searches.push(timed(|| {
            searcher.follow(document, &entry.transaction)?;
            counted(searcher.count())
        })?);
        counts.push(timed(|| {
            counted(counter.follow(document, &entry.transaction).words)
        })?);
    }
    println!("search after {name}: {}", summary(searches)?);
    println!("count after {name}: {}", summary(counts)?);
    Ok(())
}

fn slow_patterns() -> Result<(), Failure> {
    let mut text: String = SENTENCE.chars().cycle().take(LONG_PARAGRAPH).collect();
    text.push_str("yz!");
    for source in SLOW_PATTERNS {
        let pattern = pattern(source, true)?;
        let start = Instant::now();
        let outcome = match pattern.find(&text) {
            Ok(matches) => format!("{} matches", matches.len()),
            Err(error) => error.to_string(),
        };
        println!(
            "{source} on a long paragraph: {:.1?}, {outcome}",
            start.elapsed()
        );
    }
    Ok(())
}

fn measure(
    name: &str,
    repetitions: usize,
    mut step: impl FnMut() -> Result<Duration, Failure>,
) -> Result<(), Failure> {
    let times = (0..repetitions)
        .map(|_| step())
        .collect::<Result<Vec<_>, _>>()?;
    println!("{name}: {}", summary(times)?);
    Ok(())
}

fn timed(step: impl FnOnce() -> Result<(), Failure>) -> Result<Duration, Failure> {
    let start = Instant::now();
    step()?;
    Ok(start.elapsed())
}

fn summary(mut times: Vec<Duration>) -> Result<String, Failure> {
    times.sort();
    let median = times.get(times.len() / 2).ok_or("nothing was measured")?;
    let slowest = times.last().ok_or("nothing was measured")?;
    Ok(format!("median {median:.1?}, slowest {slowest:.1?}"))
}
