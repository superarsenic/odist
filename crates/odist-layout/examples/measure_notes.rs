#![forbid(unsafe_code)]

use odist_core::edit;
use odist_core::{
    Document, DocumentParts, Id, InlineObject, MarkRun, Marks, Node, NodeKind, PageSetup, Position,
    Selection, StyleRef, StyleSheet, Text,
};
use odist_layout::{Changes, DocumentLayout, NotePlace, Pool, Sheet, Wake};
use odist_text::{Typesetter, synthetic_novel};
use std::error::Error;
use std::sync::Arc;
use std::time::{Duration, Instant};

use NotePlace::{EndOfChapter, FootOfPage};

const PARAGRAPHS: usize = 6_000;
const PARAGRAPHS_PER_NOTE: usize = 6;
const WORDS_OF_NOTE: usize = 30;
const WIDTH: f32 = 700.0;
const VIEW: f32 = 1_400.0;
const ROUNDS: usize = 20;
const MARK: &str = "\u{FFFC}";

struct Here;

impl Pool for Here {
    fn run(&self, job: Box<dyn FnOnce() + Send>) {
        job();
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let sheets = [
        ("without pages", Sheet::endless(WIDTH), EndOfChapter),
        (
            "in pages, notes at the end",
            Sheet::pages(&PageSetup::default()),
            EndOfChapter,
        ),
        (
            "in pages, notes at the foot",
            Sheet::pages(&PageSetup::default()),
            FootOfPage,
        ),
    ];
    for has_notes in [false, true] {
        let document = long_chapter(has_notes)?;
        for (name, sheet, place) in &sheets {
            let notes = document.footnote_marks().len();
            println!("{PARAGRAPHS} paragraphs, {notes} notes, {name}");
            measure_all(&document, sheet.clone(), *place)?;
        }
    }
    Ok(())
}

fn measure_all(document: &Document, sheet: Sheet, place: NotePlace) -> Result<(), Box<dyn Error>> {
    let started = Instant::now();
    let mut layout = DocumentLayout::new(
        document.clone(),
        StyleSheet::default().resolved().clone(),
        sheet,
        VIEW,
        Typesetter::with_bundled_fonts(),
    );
    layout.set_note_place(place);
    println!("  opening: {:?}", started.elapsed());
    println!("  the rest on one thread: {:?}", finish(&mut layout));
    let texts = [0, PARAGRAPHS / 2].into_iter();
    for index in texts {
        let node = document.block_at(index).ok_or("too short")?.id;
        measure(&format!("in paragraph {index}"), &mut layout, node, "x")?;
        measure("a line more there", &mut layout, node, &"word ".repeat(20))?;
    }
    let marks = document.footnote_marks();
    for (note, _) in marks.iter().step_by((marks.len() / 2).max(1)).take(2) {
        let node = document.first_block_within(*note).ok_or("an empty note")?;
        measure("in a note", &mut layout, node.id, "x")?;
        let words = "word ".repeat(20);
        measure("a line more in it", &mut layout, node.id, &words)?;
    }
    Ok(())
}

fn long_chapter(has_notes: bool) -> Result<Document, Box<dyn Error>> {
    let words = synthetic_novel(PARAGRAPHS * 60, 3);
    let holder = Node::container(NodeKind::Notes);
    let mut body = Vec::new();
    let mut notes = Vec::new();
    for (index, text) in words.iter().cycle().take(PARAGRAPHS).enumerate() {
        if !has_notes || index % PARAGRAPHS_PER_NOTE > 0 {
            body.push(Node::paragraph(Text::plain(text)));
            continue;
        }
        let mut note = Node::container(NodeKind::Footnote);
        note.parent = Some(holder.id);
        body.push(Node::paragraph(marked(text, note.id)?));
        let words = Text::plain(&"note ".repeat(WORDS_OF_NOTE));
        let mut paragraph = Node::paragraph(words).styled(StyleRef::Footnote);
        paragraph.parent = Some(note.id);
        notes.extend([note, paragraph]);
    }
    if has_notes {
        body.push(holder);
        body.extend(notes);
    }
    let parts = DocumentParts::in_order(Id::generate(), body);
    Ok(Document::from_parts(parts)?)
}

fn marked(text: &str, note: Id) -> Result<Text, Box<dyn Error>> {
    let mark = Marks {
        object: Some(Arc::new(InlineObject::footnote_mark(note))),
        ..Marks::default()
    };
    let run = |length: usize, marks| -> Result<MarkRun, Box<dyn Error>> {
        let length = u32::try_from(length)?;
        Ok(MarkRun { length, marks })
    };
    let runs = vec![run(text.chars().count(), Marks::default())?, run(1, mark)?];
    Ok(Text::from_runs(&format!("{text}{MARK}"), runs).ok_or("the runs do not fit")?)
}

fn finish(layout: &mut DocumentLayout) -> Duration {
    let wake: Wake = Arc::new(|| {});
    let started = Instant::now();
    layout.continue_in_background(&Here, &wake);
    layout.take_finished();
    started.elapsed()
}

fn measure(
    name: &str,
    layout: &mut DocumentLayout,
    node: Id,
    words: &str,
) -> Result<(), Box<dyn Error>> {
    let place = Position::new(node, 3);
    layout.centre(place);
    finish(layout);
    let mut times = Vec::with_capacity(ROUNDS);
    let mut placed = 0;
    for _ in 0..ROUNDS {
        let before = layout.document().clone();
        let transaction = edit::insert_text(&before, Selection::at(place), words);
        let after = before.apply(&transaction)?;
        let changes = Changes::of(&transaction);
        let placed_before = layout.items_placed();
        let started = Instant::now();
        layout.update(after, &changes);
        times.push(started.elapsed());
        placed = layout.items_placed() - placed_before;
        let undo = odist_core::Transaction::new(transaction.inverted_operations().collect());
        layout.update(before, &Changes::of(&undo));
        finish(layout);
    }
    times.sort_unstable();
    let median = times.get(ROUNDS / 2).copied().unwrap_or_default();
    println!("  {name}: {median:?}, {placed} items placed");
    Ok(())
}
