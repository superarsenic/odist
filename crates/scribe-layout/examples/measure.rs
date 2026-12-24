#![forbid(unsafe_code)]

use scribe_core::edit::{self, is_followed_by_body};
use scribe_core::{
    Document, DocumentParts, Id, Node, PageSetup, Position, Selection, StyleSheet, Text,
    Transaction,
};
use scribe_layout::{
    Caret, CaretShape, Changes, DocumentLayout, FrameRequest, Overlays, Palette, Paper, Pool,
    Sheet, Wake,
};
use scribe_scene::{Color, Frame, Layer, Point};
use scribe_text::{Typesetter, synthetic_novel};
use std::error::Error;
use std::num::NonZero;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

const PARAGRAPHS: usize = 10_000;
const WORDS: usize = 800_000;
const WIDTH: f32 = 700.0;
const VIEW: f32 = 1_400.0;
const ROUNDS: usize = 200;
const SCROLLED: f64 = 60.0;

type Job = Box<dyn FnOnce() + Send>;

struct Threads(Sender<Job>);

impl Threads {
    fn new() -> Self {
        let (sender, receiver) = channel::<Job>();
        let receiver = Arc::new(Mutex::new(receiver));
        let count = std::thread::available_parallelism().map_or(1, NonZero::get);
        for _ in 0..count {
            let receiver = receiver.clone();
            std::thread::spawn(move || {
                loop {
                    let job = receiver
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .recv();
                    match job {
                        Ok(job) => job(),
                        Err(_) => return,
                    }
                }
            });
        }
        Self(sender)
    }
}

impl Pool for Threads {
    fn run(&self, job: Job) {
        let _ = self.0.send(job);
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let paragraphs = synthetic_novel(WORDS, 5);
    let nodes: Vec<Node> = paragraphs
        .iter()
        .take(PARAGRAPHS)
        .map(|text| Node::paragraph(Text::plain(text)))
        .collect();
    if nodes.len() != PARAGRAPHS {
        return Err(format!("the chapter has only {} paragraphs", nodes.len()).into());
    }
    let document = Document::from_parts(DocumentParts::in_order(Id::generate(), nodes))?;
    let words: usize = paragraphs
        .iter()
        .take(PARAGRAPHS)
        .map(|text| text.split(' ').count())
        .sum();
    println!("{PARAGRAPHS} paragraphs, {words} words");
    let typesetter = Typesetter::with_bundled_fonts();
    println!("\nwithout pages");
    without_pages(&document, &typesetter)?;
    println!("\nin pages");
    in_pages(&document, &typesetter)
}

fn in_pages(document: &Document, typesetter: &Typesetter) -> Result<(), Box<dyn Error>> {
    let sheet = Sheet::pages(&PageSetup::default());
    let mut layout = open(document, typesetter, sheet)?;
    println!("{:?}", layout.page_count());
    let first = document.block_at(1).ok_or("the chapter is too short")?.id;
    let position = Position::new(first, 30);
    measure_edits("on the first page", &mut layout, position)?;
    let middle = document
        .block_at(PARAGRAPHS / 2)
        .ok_or("the chapter is too short")?
        .id;
    let position = Position::new(middle, 30);
    layout.centre(position);
    measure_edits("in the middle", &mut layout, position)?;
    scrolling(&mut layout, position)?;
    hit_tests(&mut layout)?;
    zoom_in_pages(&mut layout)
}

fn zoom_in_pages(layout: &mut DocumentLayout) -> Result<(), Box<dyn Error>> {
    let done = (layout.paragraphs_laid_out(), layout.items_placed());
    let mut times = Vec::with_capacity(ROUNDS);
    for round in 0..ROUNDS {
        let zoom = 1.0 + (round % 5) as f32 / 10.0;
        let started = Instant::now();
        let paper = Paper::new(&PageSetup::default()).with_gap_between_pages(28.0 / zoom);
        layout.set_sheet(Sheet::Pages(paper));
        layout.set_view_height(VIEW / zoom);
        require_text(&frame(layout, None))?;
        times.push(started.elapsed());
    }
    println!("a zoom step with its frame: {}", summary(times));
    if done != (layout.paragraphs_laid_out(), layout.items_placed()) {
        return Err("zooming laid something out".into());
    }
    Ok(())
}

fn without_pages(document: &Document, typesetter: &Typesetter) -> Result<(), Box<dyn Error>> {
    let mut layout = open(document, typesetter, Sheet::endless(WIDTH))?;

    let middle = document
        .block_at(PARAGRAPHS / 2)
        .ok_or("the chapter is too short")?
        .id;
    let position = Position::new(middle, 30);
    layout.centre(position);
    measure_edits("in the middle", &mut layout, position)?;
    scrolling(&mut layout, position)?;
    hit_tests(&mut layout)?;
    zoom(&mut layout)
}

fn measure_edits(
    place: &str,
    layout: &mut DocumentLayout,
    position: Position,
) -> Result<(), Box<dyn Error>> {
    let caret = Selection::at(position);
    edits(
        &format!("a letter {place}"),
        layout,
        position,
        1,
        |document| edit::insert_text(document, caret, "x"),
    )?;
    edits(&format!("Enter {place}"), layout, position, 2, |document| {
        edit::break_paragraph(document, caret, &is_followed_by_body)
    })
}

fn open(
    document: &Document,
    typesetter: &Typesetter,
    sheet: Sheet,
) -> Result<DocumentLayout, Box<dyn Error>> {
    let pool = Threads::new();
    let (sender, woken) = channel();
    let wake: Wake = Arc::new(move || {
        let _ = sender.send(());
    });
    let started = Instant::now();
    let mut layout = DocumentLayout::new(
        document.clone(),
        StyleSheet::default().resolved().clone(),
        sheet,
        VIEW,
        typesetter.clone(),
    );
    require_text(&frame(&layout, None))?;
    println!("opening until the first frame: {:?}", started.elapsed());
    layout.continue_in_background(&pool, &wake);
    println!("background work handed out: {:?}", started.elapsed());
    let mut longest = Duration::ZERO;
    let mut steps = 0;
    while !layout.is_finished() {
        woken.recv_timeout(Duration::from_secs(30))?;
        let received = Instant::now();
        layout.take_finished();
        longest = longest.max(received.elapsed());
        steps += 1;
    }
    println!(
        "everything laid out: {:?}, taken over in {steps} steps, the longest {longest:?}",
        started.elapsed()
    );
    Ok(layout)
}

fn frame(layout: &DocumentLayout, position: Option<Position>) -> Frame {
    let palette = Palette {
        page: Color::WHITE,
        text: Color::BLACK,
        caret: Color::BLACK,
        selection: Color::rgb(180, 200, 255),
        matches: Color::rgb(255, 230, 120),
        line_numbers: Color::rgb(120, 120, 120),
    };
    layout.frame(&FrameRequest {
        origin: Point { x: 100.0, y: 0.0 },
        scale: 1.5,
        palette: &palette,
        overlays: Overlays {
            caret: position.map(|position| Caret {
                position,
                shape: CaretShape::Bar,
            }),
            ..Overlays::default()
        },
    })
}

fn require_text(frame: &Frame) -> Result<usize, String> {
    let runs = &frame.layer(Layer::Text).glyphs;
    let glyphs: usize = runs.iter().map(|run| run.glyphs.len()).sum();
    if glyphs < 2_000 {
        return Err(format!("the frame has only {glyphs} glyphs"));
    }
    Ok(glyphs)
}

fn edits(
    name: &str,
    layout: &mut DocumentLayout,
    position: Position,
    expected_paragraphs: u64,
    edit: impl Fn(&Document) -> Transaction,
) -> Result<(), Box<dyn Error>> {
    let mut most_placed = 0;
    let mut editing = Vec::with_capacity(ROUNDS);
    let mut updating = Vec::with_capacity(ROUNDS);
    let mut framing = Vec::with_capacity(ROUNDS);
    for _ in 0..ROUNDS {
        let before = layout.document().clone();
        let laid_out = layout.paragraphs_laid_out();
        let placed = layout.items_placed();
        let started = Instant::now();
        let transaction = edit(&before);
        let after = before.apply(&transaction)?;
        editing.push(started.elapsed());
        let started = Instant::now();
        layout.update(after, &Changes::of(&transaction));
        layout.reveal(position, 0.0, 0.0);
        updating.push(started.elapsed());
        let started = Instant::now();
        require_text(&frame(layout, Some(position)))?;
        framing.push(started.elapsed());
        if layout.paragraphs_laid_out() != laid_out + expected_paragraphs {
            return Err(format!("{name} laid out other paragraphs than expected").into());
        }
        most_placed = most_placed.max(layout.items_placed() - placed);
        let undo = Transaction::new(transaction.inverted_operations().collect());
        layout.update(before, &Changes::of(&undo));
    }
    println!(
        "{name}: document {}, layout {}, frame {}, at most {most_placed} items placed",
        summary(editing),
        summary(updating),
        summary(framing)
    );
    Ok(())
}

fn scrolling(layout: &mut DocumentLayout, position: Position) -> Result<(), Box<dyn Error>> {
    let mut times = Vec::with_capacity(ROUNDS);
    let mut glyphs = 0;
    for _ in 0..ROUNDS {
        let started = Instant::now();
        layout.scroll_by(SCROLLED);
        let frame = frame(layout, Some(position));
        times.push(started.elapsed());
        glyphs += require_text(&frame)?;
    }
    println!(
        "scrolling with a frame of {} glyphs: {}",
        glyphs / ROUNDS,
        summary(times)
    );
    Ok(())
}

fn hit_tests(layout: &mut DocumentLayout) -> Result<(), Box<dyn Error>> {
    let mut times = Vec::with_capacity(ROUNDS);
    for round in 0..ROUNDS {
        let point = Point {
            x: 300.0,
            y: VIEW * round as f32 / ROUNDS as f32,
        };
        let started = Instant::now();
        let hit = layout.hit_test(point);
        times.push(started.elapsed());
        hit.ok_or("nothing was hit")?;
    }
    println!("hit test: {}", summary(times));
    Ok(())
}

fn zoom(layout: &mut DocumentLayout) -> Result<(), Box<dyn Error>> {
    let started = Instant::now();
    layout.set_sheet(Sheet::endless(WIDTH / 1.1));
    require_text(&frame(layout, None))?;
    println!("a new width until the first frame: {:?}", started.elapsed());
    Ok(())
}

fn summary(mut times: Vec<Duration>) -> String {
    times.sort();
    format!(
        "{:?} (slowest {:?})",
        times[times.len() / 2],
        times[times.len() - 1]
    )
}
