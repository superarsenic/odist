#![forbid(unsafe_code)]

use scribe_core::{
    CharOffset, Document, DocumentParts, History, Id, Node, Operation, Text, Transaction,
};
use std::error::Error;
use std::sync::Arc;
use std::time::{Duration, Instant};

const PARAGRAPHS: usize = 10_000;
const REPETITIONS: usize = 200;
const SENTENCE: &str = "The lighthouse keeper counted the ships, as she did every evening. ";

fn main() -> Result<(), Box<dyn Error>> {
    let nodes = (0..PARAGRAPHS)
        .map(|_| Node::paragraph(Text::plain(&SENTENCE.repeat(4))))
        .collect();
    let document = Document::from_parts(DocumentParts::in_order(Id::generate(), nodes))?;
    let middle = document
        .block_at(PARAGRAPHS / 2)
        .ok_or("the chapter is too short")?
        .id;
    let mut history = History::new(document, Id::generate(), Id::generate());

    report("typing a letter", &mut history, |history| {
        history.commit(Transaction::new(vec![Operation::InsertText {
            node: middle,
            offset: CharOffset(3),
            text: Text::plain("x"),
        }]))?;
        Ok(())
    })?;
    report("inserting a paragraph", &mut history, |history| {
        history.commit(Transaction::new(vec![Operation::InsertNode {
            after: Some(middle),
            node: Arc::new(Node::paragraph(Text::default())),
        }]))?;
        Ok(())
    })?;
    report("the same with a new index", &mut history, |history| {
        history.commit(Transaction::new(vec![Operation::InsertNode {
            after: Some(middle),
            node: Arc::new(Node::paragraph(Text::default())),
        }]))?;
        history.document().block_index(middle).ok_or("lost")?;
        Ok(())
    })?;
    Ok(())
}

fn report(
    name: &str,
    history: &mut History,
    mut step: impl FnMut(&mut History) -> Result<(), Box<dyn Error>>,
) -> Result<(), Box<dyn Error>> {
    let mut times: Vec<Duration> = Vec::with_capacity(REPETITIONS);
    for _ in 0..REPETITIONS {
        let start = Instant::now();
        step(history)?;
        times.push(start.elapsed());
    }
    times.sort();
    println!(
        "{name}: median {:?}, slowest {:?}",
        times[REPETITIONS / 2],
        times[REPETITIONS - 1]
    );
    Ok(())
}
