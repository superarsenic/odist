#![forbid(unsafe_code)]

mod support;

use odist_core::edit::{self, Side, is_followed_by_body};
use odist_core::{Document, History, Id, PageSetup, Position, Selection, StyleSheet, Transaction};
use odist_layout::{
    Caret, CaretShape, Changes, DocumentLayout, FrameRequest, LineNumbers, Overlays, Palette,
    Sheet, Wake,
};
use odist_scene::{Color, Frame, Layer, Point};
use odist_store::DocumentStore;
use odist_text::Typesetter;
use std::error::Error;
use std::path::Path;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};
use support::chapters::{Chapter, TABLE_COLUMNS, novel, rulebook};
use support::{Threads, median_and_worst, waking};

const WORDS: usize = 200_000;
const WIDTH: f32 = 700.0;
const VIEW: f32 = 1_400.0;
const EDITS: usize = 200;
const OPENINGS: usize = 15;
const LARGE_CHANGES: usize = 20;
const FEWEST_GLYPHS: usize = 1_000;
const LONGEST_STEP: Duration = Duration::from_millis(1);
const FRAME_GOAL: Duration = Duration::from_millis(4);
const OPENING_GOAL: Duration = Duration::from_millis(200);
const PATIENCE: Duration = Duration::from_secs(30);

type Outcome<T = ()> = Result<T, Box<dyn Error>>;

const PALETTE: Palette = Palette {
    page: Color::WHITE,
    text: Color::BLACK,
    caret: Color::BLACK,
    selection: Color::rgb(180, 200, 255),
    matches: Color::rgb(255, 230, 120),
    unknown_words: Color::BLACK,
    line_numbers: Color::rgb(120, 120, 120),
};

fn main() -> Outcome {
    let folder = std::env::temp_dir().join(format!("odist-measure-{}", Id::generate()));
    std::fs::create_dir(&folder)?;
    let measured = measure_everything(&folder);
    std::fs::remove_dir_all(&folder)?;
    measured
}

fn measure_everything(folder: &Path) -> Outcome {
    for (name, chapter) in [
        ("the novel", novel(WORDS)?),
        ("the rulebook", rulebook(WORDS)?),
    ] {
        println!(
            "\n{name}: {} words, {} paragraphs",
            chapter.words,
            chapter.document.block_count()
        );
        let path = folder.join("chapter.odist");
        DocumentStore::create(&path, &chapter.document, &[])?.close()?;
        measure_reading(&path, &chapter)?;
        for (kind, sheet) in [
            ("without pages", Sheet::endless(WIDTH)),
            ("in pages", Sheet::pages(&PageSetup::default())),
        ] {
            println!(" {kind}");
            measure_opening(&path, sheet.clone())?;
            measure_work(&chapter, sheet)?;
        }
        std::fs::remove_file(path)?;
    }
    Ok(())
}

fn report(name: &str, goal: Duration, times: Vec<Duration>) {
    let runs = times.len();
    let (median, worst) = median_and_worst(times);
    let verdict = match (median < goal, worst < goal) {
        (true, true) => "ok",
        (true, false) => "ok, worst is over",
        (false, _) => "MISSED",
    };
    let [median, worst, goal] = [median, worst, goal].map(|time| time.as_secs_f64() * 1_000.0);
    println!("  {name:<44} {median:>8.3} {worst:>8.3} ms of {runs:>3}, goal {goal}: {verdict}");
}

fn measure_reading(path: &Path, chapter: &Chapter) -> Outcome {
    let mut times = Vec::with_capacity(OPENINGS);
    for _ in 0..OPENINGS {
        let started = Instant::now();
        let store = DocumentStore::open(path)?;
        times.push(started.elapsed());
        if store.document() != &chapter.document {
            return Err("another document was read".into());
        }
    }
    report("reading the file", OPENING_GOAL, times);
    let times = (0..OPENINGS).map(|_| {
        let started = Instant::now();
        std::hint::black_box(Typesetter::with_bundled_fonts());
        started.elapsed()
    });
    report("reading the fonts", OPENING_GOAL, times.collect());
    Ok(())
}

fn measure_opening(path: &Path, sheet: Sheet) -> Outcome {
    let pool = Threads::new();
    let mut whole = Vec::with_capacity(OPENINGS);
    let mut without_reading = Vec::with_capacity(OPENINGS);
    let mut jumping = Vec::with_capacity(OPENINGS);
    let mut settling = Vec::with_capacity(OPENINGS);
    let mut steps = Vec::new();
    for _ in 0..OPENINGS {
        let started = Instant::now();
        let store = DocumentStore::open(path)?;
        let read = Instant::now();
        let mut editor = Editor::open(store.document().clone(), sheet.clone(), &pool)?;
        editor.go_on()?;
        whole.push(started.elapsed());
        without_reading.push(read.elapsed());
        let shown = Instant::now();
        editor.jump_to_the_end()?;
        jumping.push(shown.elapsed());
        steps.extend(editor.settle()?);
        settling.push(shown.elapsed());
    }
    report("opening, with reading and fonts", OPENING_GOAL, whole);
    report("opening, without reading", OPENING_GOAL, without_reading);
    report("jumping to the end while laying out", FRAME_GOAL, jumping);
    report("one step of taking over the rest", FRAME_GOAL, steps);
    let (median, worst) = median_and_worst(settling);
    println!("  everything laid out after {median:?}, at worst {worst:?}");
    Ok(())
}

fn measure_work(chapter: &Chapter, sheet: Sheet) -> Outcome {
    let pool = Threads::new();
    let mut editor = Editor::open(chapter.document.clone(), sheet.clone(), &pool)?;
    editor.settle()?;
    let places = [
        ("at the start", Some(chapter.first)),
        ("in the middle", Some(chapter.middle)),
        ("at the end", Some(chapter.last)),
        ("in a cell", chapter.middle_cell),
        ("in a paragraph with a note", chapter.noted),
    ];
    for (place, block) in places {
        let Some(block) = block else {
            continue;
        };
        editor.go_to(Position::new(block, 3))?;
        editor.repeat(&format!("a letter {place}"), EDITS, 1, |document, caret| {
            edit::insert_text(document, caret, "x")
        })?;
        editor.repeat(&format!("Enter {place}"), EDITS, 2, |document, caret| {
            edit::break_paragraph(document, caret, &is_followed_by_body)
        })?;
    }
    if let Some(cell) = chapter.middle_cell {
        editor.go_to(Position::new(cell, 0))?;
        let cells = TABLE_COLUMNS as u64;
        editor.repeat("a new table row", EDITS, cells, |document, caret| {
            edit::insert_table_row(document, caret, Side::After)
        })?;
        editor.repeat("another column width", EDITS, cells, |document, caret| {
            edit::set_column_width(document, caret, 0.4)
        })?;
    }
    editor.go_to(Position::new(chapter.middle, 3))?;
    editor.change_the_sheet(sheet)?;
    editor.scroll()?;
    editor.draw_often()
}

struct Editor<'a> {
    history: History,
    layout: DocumentLayout,
    pool: &'a Threads,
    wake: Wake,
    woken: Receiver<()>,
    caret: Position,
}

impl<'a> Editor<'a> {
    fn open(document: Document, sheet: Sheet, pool: &'a Threads) -> Outcome<Self> {
        let (wake, woken) = waking();
        let first = document.block_at(0).ok_or("an empty chapter")?.id;
        let mut layout = DocumentLayout::new(
            document.clone(),
            StyleSheet::default().resolved().clone(),
            sheet,
            VIEW,
            Typesetter::with_bundled_fonts(),
        );
        layout.work_in_steps_of(Some(LONGEST_STEP));
        Ok(Self {
            layout,
            history: History::new(document, Id::generate(), Id::generate()),
            pool,
            wake,
            woken,
            caret: Position::new(first, 0),
        })
    }

    fn go_on(&mut self) -> Outcome {
        self.layout.continue_in_background(self.pool, &self.wake);
        self.draw()
    }

    fn draw(&self) -> Outcome {
        let request = FrameRequest {
            origin: Point { x: 100.0, y: 0.0 },
            scale: 1.5,
            palette: &PALETTE,
            overlays: Overlays {
                selection: Some(Selection::at(self.caret)),
                caret: Some(Caret {
                    position: self.caret,
                    shape: CaretShape::Bar,
                    thickness: 2.0,
                }),
                ..Overlays::default()
            },
        };
        let mut frame = self.layout.frame(&request);
        let numbers = LineNumbers {
            caret: self.caret,
            counts_from_caret: true,
            paragraph_bars: true,
            color: Color::rgb(120, 120, 120),
            current: Color::BLACK,
            zoom: 1.0,
        };
        self.layout
            .draw_line_numbers(&mut frame, &request, &numbers);
        require_a_full_view(&frame)
    }

    fn settle(&mut self) -> Outcome<Vec<Duration>> {
        let mut steps = Vec::new();
        self.layout.continue_in_background(self.pool, &self.wake);
        while !self.layout.is_finished() {
            self.woken.recv_timeout(PATIENCE)?;
            let started = Instant::now();
            let progress = self.layout.take_finished();
            self.go_on()?;
            if progress.changed {
                steps.push(started.elapsed());
            }
        }
        Ok(steps)
    }

    fn go_to(&mut self, position: Position) -> Outcome {
        self.caret = position;
        self.layout.centre(position);
        self.settle()?;
        Ok(())
    }

    fn update(&mut self, transaction: Transaction) -> Outcome {
        let entry = self.history.commit(transaction)?;
        let entry = entry.ok_or("nothing was changed")?;
        let changes = Changes::of(&entry.transaction);
        self.layout
            .update(self.history.document().clone(), &changes);
        if let Some(selection) = entry.transaction.selection_after {
            self.caret = selection.caret;
        }
        self.layout.reveal(self.caret, 0.0, 0.0);
        Ok(())
    }

    fn undo(&mut self) -> Outcome {
        let entry = self.history.undo(0)?.ok_or("nothing to undo")?;
        let changes = Changes::of(&entry.transaction);
        self.layout
            .update(self.history.document().clone(), &changes);
        self.settle()?;
        self.history.take_log();
        Ok(())
    }

    fn repeat(
        &mut self,
        name: &str,
        times: usize,
        fewest_laid_out: u64,
        edit: impl Fn(&Document, Selection) -> Transaction,
    ) -> Outcome {
        let mut taken = Vec::with_capacity(times);
        let caret = self.caret;
        for _ in 0..times {
            self.history.break_undo_group();
            let laid_out = self.layout.paragraphs_laid_out();
            let started = Instant::now();
            let transaction = edit(self.history.document(), Selection::at(caret));
            self.update(transaction)?;
            self.go_on()?;
            taken.push(started.elapsed());
            if self.layout.paragraphs_laid_out() < laid_out + fewest_laid_out {
                return Err(format!("{name} laid out too little").into());
            }
            if self.layout.caret_rectangle(self.caret).is_none() {
                return Err(format!("{name} lost the caret").into());
            }
            self.undo()?;
            self.caret = caret;
        }
        report(name, FRAME_GOAL, taken);
        Ok(())
    }

    fn change_the_sheet(&mut self, sheet: Sheet) -> Outcome {
        let other = match sheet {
            Sheet::Endless { .. } => Sheet::endless(WIDTH * 0.9),
            Sheet::Pages(_) => {
                let mut setup = PageSetup::default();
                setup.margins.left += 10.0;
                Sheet::pages(&setup)
            }
        };
        let mut taken = Vec::with_capacity(LARGE_CHANGES);
        let mut steps = Vec::new();
        let caret = self.layout.caret_rectangle(self.caret);
        for round in 0..LARGE_CHANGES {
            let new = if round % 2 == 0 {
                other.clone()
            } else {
                sheet.clone()
            };
            let laid_out = self.layout.paragraphs_laid_out();
            let started = Instant::now();
            self.layout.set_sheet(new);
            self.go_on()?;
            taken.push(started.elapsed());
            if self.layout.is_finished() || self.layout.paragraphs_laid_out() == laid_out {
                return Err("the new width changed nothing".into());
            }
            steps.extend(self.settle()?);
        }
        if caret.is_none() || self.layout.caret_rectangle(self.caret).is_none() {
            return Err("the caret was lost".into());
        }
        report("another page setup or width", FRAME_GOAL, taken);
        report("one step of taking over the rest", FRAME_GOAL, steps);
        Ok(())
    }

    fn jump_to_the_end(&mut self) -> Outcome {
        let document = self.history.document();
        let last = document.last_block().ok_or("an empty chapter")?;
        let end = Position::new(last.id, last.text_length());
        let before = self.layout.top();
        self.caret = end;
        self.layout.reveal(end, 0.0, 0.0);
        self.go_on()?;
        let caret = self.layout.caret_rectangle(end).ok_or("no caret")?;
        let is_in_view = caret.y >= 0.0 && caret.bottom() <= VIEW + 1.0;
        if self.layout.top() <= before || !is_in_view {
            return Err("the end was not reached".into());
        }
        Ok(())
    }

    fn scroll(&mut self) -> Outcome {
        let mut taken = Vec::with_capacity(EDITS);
        let caret = self.caret;
        self.layout.scroll_to(0.0);
        for _ in 0..EDITS {
            let top = self.layout.top();
            let started = Instant::now();
            self.layout.scroll_by(f64::from(VIEW));
            self.go_on()?;
            taken.push(started.elapsed());
            if (self.layout.top() - top - f64::from(VIEW)).abs() > 1.0 {
                return Err("the view did not move by a page".into());
            }
        }
        report("scrolling by a page", FRAME_GOAL, taken);
        let mut taken = Vec::with_capacity(EDITS);
        for _ in 0..EDITS {
            self.layout.scroll_to(0.0);
            let started = Instant::now();
            self.jump_to_the_end()?;
            taken.push(started.elapsed());
        }
        self.caret = caret;
        report("jumping to the end", FRAME_GOAL, taken);
        Ok(())
    }

    fn draw_often(&mut self) -> Outcome {
        self.layout.centre(self.caret);
        let mut taken = Vec::with_capacity(EDITS);
        for _ in 0..EDITS {
            let started = Instant::now();
            self.draw()?;
            taken.push(started.elapsed());
        }
        report("a frame with line numbers", FRAME_GOAL, taken);
        Ok(())
    }
}

fn require_a_full_view(frame: &Frame) -> Outcome {
    let glyphs = |layer| -> usize {
        let runs = &frame.layer(layer).glyphs;
        runs.iter().map(|run| run.glyphs.len()).sum()
    };
    if glyphs(Layer::Text) < FEWEST_GLYPHS || glyphs(Layer::LineNumbers) == 0 {
        return Err("the frame shows too little".into());
    }
    Ok(())
}
