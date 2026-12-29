#![forbid(unsafe_code)]

use odist_core::edit::{self, is_followed_by_body};
use odist_core::{
    Attributes, Document, DocumentParts, Id, ListItem, ListKind, Node, PageSetup, Position,
    Selection, StyleSheet, Text, Transaction, attribute,
};
use odist_layout::{Changes, DocumentLayout, FrameRequest, Overlays, Palette, Pool, Sheet, Wake};
use odist_scene::{Color, Point};
use odist_text::{Typesetter, synthetic_novel};
use std::error::Error;
use std::sync::Arc;
use std::time::{Duration, Instant};

const ENTRIES: usize = 10_000;
const ENTRIES_PER_TASK: usize = 5;
const WIDTH: f32 = 700.0;
const VIEW: f32 = 1_400.0;
const ROUNDS: usize = 20;
const PALETTE: Palette = Palette {
    page: Color::WHITE,
    text: Color::BLACK,
    caret: Color::BLACK,
    selection: Color::BLACK,
    matches: Color::BLACK,
    unknown_words: Color::BLACK,
    line_numbers: Color::BLACK,
};

struct Here;

impl Pool for Here {
    fn run(&self, job: Box<dyn FnOnce() + Send>) {
        job();
    }
}

type Edit = fn(&Document, Selection) -> Transaction;

fn main() -> Result<(), Box<dyn Error>> {
    let document = long_list()?;
    let sheets = [
        ("without pages", Sheet::endless(WIDTH)),
        ("in pages", Sheet::pages(&PageSetup::default())),
    ];
    for (name, sheet) in sheets {
        println!("{ENTRIES} entries, {name}");
        let started = Instant::now();
        let mut layout = DocumentLayout::new(
            document.clone(),
            StyleSheet::default().resolved().clone(),
            sheet,
            VIEW,
            Typesetter::with_bundled_fonts(),
        );
        println!("opening until the first frame: {:?}", started.elapsed());
        println!("all of it on one thread: {:?}", finish(&mut layout));
        let edits: [(&str, Edit); 2] = [
            ("a letter", |document, place| {
                edit::insert_text(document, place, "x")
            }),
            ("Enter", |document, place| {
                edit::split_paragraph(document, place, &is_followed_by_body)
            }),
        ];
        for (edit_name, edit) in edits {
            measure(edit_name, &mut layout, edit)?;
        }
    }
    Ok(())
}

fn long_list() -> Result<Document, Box<dyn Error>> {
    let words = synthetic_novel(ENTRIES * 20, 3);
    let nodes = words.iter().cycle().take(ENTRIES).enumerate();
    let nodes = nodes.map(|(index, text)| {
        let kind = if index % ENTRIES_PER_TASK == 1 {
            ListItem::new(ListKind::Task, 1)
        } else {
            ListItem::new(ListKind::Number, 0)
        };
        let item = Some(kind.to_attribute());
        Node {
            attributes: Attributes::default().with(attribute::LIST, item),
            ..Node::paragraph(Text::plain(text))
        }
    });
    let parts = DocumentParts::in_order(Id::generate(), nodes.collect());
    Ok(Document::from_parts(parts)?)
}

fn finish(layout: &mut DocumentLayout) -> Duration {
    let wake: Wake = Arc::new(|| {});
    let started = Instant::now();
    layout.continue_in_background(&Here, &wake);
    layout.take_finished();
    started.elapsed()
}

fn measure(name: &str, layout: &mut DocumentLayout, edit: Edit) -> Result<(), Box<dyn Error>> {
    let first = layout.document().block_at(0).ok_or("the list is empty")?.id;
    let place = Selection::at(Position::new(first, 3));
    let mut updating = Vec::with_capacity(ROUNDS);
    let mut framing = Vec::with_capacity(ROUNDS);
    let mut later = Vec::with_capacity(ROUNDS);
    for _ in 0..ROUNDS {
        let before = layout.document().clone();
        let transaction = edit(&before, place);
        let after = before.apply(&transaction)?;
        let changes = Changes::of(&transaction);
        let started = Instant::now();
        layout.update(after, &changes);
        updating.push(started.elapsed());
        let started = Instant::now();
        layout.frame(&FrameRequest {
            origin: Point { x: 0.0, y: 0.0 },
            scale: 1.0,
            palette: &PALETTE,
            overlays: Overlays::default(),
        });
        framing.push(started.elapsed());
        later.push(finish(layout));
        let undo = Changes::of(&Transaction::new(
            transaction.inverted_operations().collect(),
        ));
        layout.update(before, &undo);
        finish(layout);
    }
    println!(
        "{name} in the first entry: layout {:?}, frame {:?}, the rest in the background {:?}",
        median(updating),
        median(framing),
        median(later)
    );
    Ok(())
}

fn median(mut times: Vec<Duration>) -> Duration {
    times.sort_unstable();
    times.get(times.len() / 2).copied().unwrap_or_default()
}
