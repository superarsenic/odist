#![forbid(unsafe_code)]

use scribe_core::edit::{self, TextReplacement, is_followed_by_body};
use scribe_core::{
    ApplyError, CharOffset, Document, DocumentParts, History, Id, Look, Node, Position, Selection,
    Text, Transaction,
};
use std::error::Error;
use std::time::{Duration, Instant};

const PARAGRAPHS: usize = 10_000;
const SELECTED: usize = 5_000;
const QUICK: usize = 200;
const SLOW: usize = 15;
const SENTENCE: &str = "The lighthouse keeper counted the ships, as she did every evening. ";

fn main() -> Result<(), Box<dyn Error>> {
    let nodes = (0..PARAGRAPHS)
        .map(|_| Node::paragraph(Text::plain(&SENTENCE.repeat(4))))
        .collect();
    let document = Document::from_parts(DocumentParts::in_order(Id::generate(), nodes))?;
    let at = |index: usize, offset: u32| {
        let node = document.block_at(index).ok_or("the chapter is too short")?;
        Ok::<Position, Box<dyn Error>>(Position::new(node.id, offset))
    };
    let start = Selection::at(at(PARAGRAPHS / 2, 0)?);
    let caret = Selection::at(at(PARAGRAPHS / 2, 30)?);
    let half = Selection {
        anchor: at(SELECTED / 2, 10)?,
        caret: at(SELECTED / 2 + SELECTED, 10)?,
    };
    let everything = Selection {
        anchor: at(0, 0)?,
        caret: at(PARAGRAPHS - 1, 20)?,
    };
    let replacements: Vec<TextReplacement> = document
        .blocks()
        .map(|node| TextReplacement {
            node: node.id,
            from: CharOffset(4),
            to: CharOffset(14),
            text: "ferry".into(),
        })
        .collect();

    report("typing a letter", QUICK, &document, |document| {
        edit::insert_text(document, caret, "x")
    })?;
    report("Enter", QUICK, &document, |document| {
        edit::break_paragraph(document, caret, &is_followed_by_body)
    })?;
    report("Backspace at the start", QUICK, &document, |document| {
        edit::delete_backward(document, start, 1)
    })?;
    report("deleting 5,000 paragraphs", SLOW, &document, |document| {
        edit::delete_selection(document, half)
    })?;
    report("deleting the chapter", SLOW, &document, |document| {
        edit::delete_selection(document, everything)
    })?;
    report("making it all bold", SLOW, &document, |document| {
        edit::toggle_look(document, everything, Look::BOLD)
    })?;
    report("replacing 10,000 words", SLOW, &document, |document| {
        edit::replace_text(document, caret, &replacements)
    })?;
    report_index(&document, caret)
}

fn report(
    name: &str,
    repetitions: usize,
    document: &Document,
    edit: impl Fn(&Document) -> Transaction,
) -> Result<(), Box<dyn Error>> {
    let mut history = new_history(document);
    let mut edits = Vec::with_capacity(repetitions);
    let mut undos = Vec::with_capacity(repetitions);
    for _ in 0..repetitions {
        edits.push(timed(|| {
            let transaction = edit(history.document());
            history.commit(transaction)
        })?);
        undos.push(timed(|| history.undo(0))?);
    }
    println!("{name}: {}; undo: {}", summary(edits), summary(undos));
    Ok(())
}

fn report_index(document: &Document, caret: Selection) -> Result<(), Box<dyn Error>> {
    let mut history = new_history(document);
    let mut times = Vec::with_capacity(QUICK);
    for _ in 0..QUICK {
        history.commit(edit::insert_text(history.document(), caret, "\n"))?;
        let start = Instant::now();
        let index = history.document().block_index(caret.caret.node);
        times.push(start.elapsed());
        index.ok_or("the paragraph is gone")?;
    }
    println!("a new index after Enter: {}", summary(times));
    Ok(())
}

fn new_history(document: &Document) -> History {
    History::new(document.clone(), Id::generate(), Id::generate())
}

fn timed<T>(
    step: impl FnOnce() -> Result<Option<T>, ApplyError>,
) -> Result<Duration, Box<dyn Error>> {
    let start = Instant::now();
    let entry = step()?;
    let elapsed = start.elapsed();
    entry.ok_or("nothing was changed")?;
    Ok(elapsed)
}

fn summary(mut times: Vec<Duration>) -> String {
    times.sort();
    let median = times.get(times.len() / 2).copied().unwrap_or_default();
    let slowest = times.last().copied().unwrap_or_default();
    format!("median {median:.1?}, slowest {slowest:.1?}")
}
