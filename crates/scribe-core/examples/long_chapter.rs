#![forbid(unsafe_code)]

use scribe_core::edit::{self, TextReplacement, is_followed_by_body};
use scribe_core::{
    Annotation, AnnotationRole, ApplyError, CharOffset, Content, Document, DocumentParts, History,
    Id, ListItem, ListKind, Look, Marks, Node, Numbers, Position, Selection, StyleRef, Text,
    Transaction, attribute,
};
use std::error::Error;
use std::time::{Duration, Instant};

const PARAGRAPHS: usize = 10_000;
const SELECTED: usize = 5_000;
const NOTES: usize = 1_000;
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
    let fragment = edit::copy_fragment(&document, half);
    report("pasting 5,000 paragraphs", SLOW, &document, |document| {
        edit::paste_fragment(document, caret, &fragment)
    })?;
    let mut copies = Vec::with_capacity(SLOW);
    for _ in 0..SLOW {
        let start = Instant::now();
        let copy = edit::copy_fragment(&document, half);
        copies.push(start.elapsed());
        copy.block_at(SELECTED).ok_or("the copy is too short")?;
    }
    println!("copying 5,000 paragraphs: {}", summary(copies));
    report("deleting the chapter", SLOW, &document, |document| {
        edit::delete_selection(document, everything)
    })?;
    report("making it all bold", SLOW, &document, |document| {
        edit::toggle_look(document, everything, Look::BOLD)
    })?;
    report("replacing 10,000 words", SLOW, &document, |document| {
        edit::replace_text(document, caret, &replacements)
    })?;
    report_index(&document, caret)?;
    report_numbers()?;
    report_notes(&document, caret)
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

fn report_notes(document: &Document, caret: Selection) -> Result<(), Box<dyn Error>> {
    let mut history = new_history(document);
    let annotated: Vec<Id> = document
        .blocks()
        .step_by(PARAGRAPHS / NOTES)
        .map(|node| node.id)
        .collect();
    for node in &annotated {
        let range = Selection {
            anchor: Position::new(*node, 10),
            caret: Position::new(*node, 20),
        };
        let comment = Annotation {
            id: Id::generate(),
            kind: "comment".into(),
            author: Id::generate(),
            created_ms: 0,
            parent: None,
            text: "why?".into(),
            former_look: None,
            data: serde_json::Value::Null,
        };
        let role = AnnotationRole::Range;
        history.commit(edit::annotate(history.document(), range, &comment, role))?;
        let place = Selection::at(Position::new(*node, 5));
        let footnote = edit::insert_footnote(history.document(), place, &Marks::default());
        history.commit(footnote)?;
    }
    let document = history.document();
    let middle = *annotated.get(NOTES / 2).ok_or("too few notes")?;
    let at = |offset| Selection::at(Position::new(middle, offset));
    println!("with {NOTES} notes and comments:");
    report("typing a letter", QUICK, document, |document| {
        edit::insert_text(document, caret, "x")
    })?;
    report("Enter", QUICK, document, |document| {
        edit::break_paragraph(document, caret, &is_followed_by_body)
    })?;
    report("Backspace in a comment", QUICK, document, |document| {
        edit::delete_backward(document, at(15), 1)
    })?;
    report("inserting a note", QUICK, document, |document| {
        edit::insert_footnote(document, at(1), &Marks::default())
    })?;
    report("deleting a note", QUICK, document, |document| {
        edit::delete_backward(document, at(6), 1)
    })?;
    report("deleting a comment", QUICK, document, |document| {
        let range = Selection {
            anchor: Position::new(middle, 11),
            caret: Position::new(middle, 21),
        };
        edit::delete_selection(document, range)
    })
}

fn report_numbers() -> Result<(), Box<dyn Error>> {
    for kind in [ListKind::Number, ListKind::Bullet] {
        let nodes = (0..PARAGRAPHS).map(|index| {
            let node = Node::paragraph(Text::plain(SENTENCE));
            if !(PARAGRAPHS / 4..PARAGRAPHS / 4 * 3).contains(&index) {
                return node;
            }
            let item = ListItem::new(kind, 0).to_attribute();
            let attributes = node.attributes.with(attribute::LIST, Some(item));
            Node { attributes, ..node }
        });
        let mut nodes: Vec<Node> = nodes.collect();
        if let Some(node) = nodes.first_mut() {
            node.style = StyleRef::Caption;
            node.content = Content::Text(Text::plain("Table 1: ships"));
        }
        let document = Document::from_parts(DocumentParts::in_order(Id::generate(), nodes))?;
        println!("half of the chapter is one list of kind {kind:?}:");
        report_following("a letter", &document, PARAGRAPHS / 2, "x")?;
        report_following("Enter in the list", &document, PARAGRAPHS / 2, "\n")?;
        report_following(
            "Enter near its end",
            &document,
            PARAGRAPHS / 4 * 3 - 5,
            "\n",
        )?;
        report_following("Enter after the list", &document, PARAGRAPHS - 9, "\n")?;
        report_following("a letter in a caption", &document, 0, "x")?;
    }
    Ok(())
}

fn report_following(
    name: &str,
    document: &Document,
    index: usize,
    text: &str,
) -> Result<(), Box<dyn Error>> {
    let mut history = new_history(document);
    let mut numbers = Numbers::of(document);
    let node = document.block_at(index).ok_or("the chapter is too short")?;
    let caret = Selection::at(Position::new(node.id, 10));
    let mut commits = Vec::with_capacity(QUICK);
    let mut times = Vec::with_capacity(QUICK);
    let mut changed = 0;
    for _ in 0..QUICK {
        let start = Instant::now();
        let entry = history.commit(edit::insert_text(history.document(), caret, text))?;
        commits.push(start.elapsed());
        let entry = entry.ok_or("nothing was changed")?;
        let start = Instant::now();
        changed = numbers.follow(history.document(), &entry.transaction).len();
        times.push(start.elapsed());
        history.undo(0)?;
        numbers = numbers_after_undo(numbers, &history, &entry.transaction);
    }
    println!(
        "  {name}: {}; numbers: {}; {changed} changed",
        summary(commits),
        summary(times)
    );
    Ok(())
}

fn numbers_after_undo(
    mut numbers: Numbers,
    history: &History,
    transaction: &Transaction,
) -> Numbers {
    let back = Transaction::new(transaction.inverted_operations().collect());
    numbers.follow(history.document(), &back);
    numbers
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
