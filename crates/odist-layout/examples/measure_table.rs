#![forbid(unsafe_code)]

use odist_core::{
    Document, DocumentParts, Id, MAX_TABLE_SPAN, Node, NodeKind, PageSetup, Position, Selection,
    StyleSheet, Text, attribute, edit,
};
use odist_layout::{
    Caret, CaretShape, Changes, DocumentLayout, FrameRequest, Overlays, Palette, Pool, Sheet,
};
use odist_scene::{Color, Layer, Point};
use odist_text::Typesetter;
use std::error::Error;
use std::sync::Arc;
use std::time::{Duration, Instant};

const ROWS: usize = 2_000;
const COLUMNS: usize = 10;
const JOINED_COLUMN: usize = 1;
const WIDTH: f32 = 700.0;
const VIEW: f32 = 1_400.0;
const TEN_LINES: &str =
    "\u{2028}\u{2028}\u{2028}\u{2028}\u{2028}\u{2028}\u{2028}\u{2028}\u{2028}\u{2028}";
const ROUNDS: usize = 200;

type Job = Box<dyn FnOnce() + Send>;

struct AtOnce;

impl Pool for AtOnce {
    fn run(&self, job: Job) {
        job();
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    for (rows, joined) in [
        ("separate rows", 1),
        ("rows joined by merged cells", MAX_TABLE_SPAN),
    ] {
        println!("\n{rows}, without pages");
        measure(Sheet::endless(WIDTH), joined)?;
        println!("\n{rows}, in pages");
        measure(Sheet::pages(&PageSetup::default()), joined)?;
        println!("\n{rows}, in two columns");
        let columns = PageSetup {
            columns: 2,
            ..PageSetup::default()
        };
        measure(Sheet::pages(&columns), joined)?;
    }
    Ok(())
}

fn measure(sheet: Sheet, joined: usize) -> Result<(), Box<dyn Error>> {
    let table = Node::container(NodeKind::Table);
    let table_id = table.id;
    let above = Node::paragraph(Text::plain("above"));
    let above_id = above.id;
    let below = Node::paragraph(Text::plain("below"));
    let mut nodes = vec![above, table];
    let mut firsts = Vec::with_capacity(ROWS);
    for row in 0..ROWS {
        let holder = Node::container(NodeKind::Row).inside(table_id);
        let row_id = holder.id;
        nodes.push(holder);
        for column in 0..COLUMNS {
            let is_joined = joined > 1 && column == JOINED_COLUMN;
            if is_joined && row % joined != 0 {
                continue;
            }
            let mut cell = Node::container(NodeKind::Cell).inside(row_id);
            if is_joined {
                cell.attributes = cell
                    .attributes
                    .with(attribute::ROW_SPAN, Some(joined.into()));
            }
            let text = Text::plain(&format!("{row} and {column}"));
            let paragraph = Node::paragraph(text).inside(cell.id);
            if column == 0 {
                firsts.push(paragraph.id);
            }
            nodes.extend([cell, paragraph]);
        }
    }
    nodes.push(with_one_column(below));
    let document = Document::from_parts(DocumentParts::in_order(Id::generate(), nodes))?;
    let started = Instant::now();
    let mut layout = DocumentLayout::new(
        document,
        StyleSheet::default().resolved().clone(),
        sheet,
        VIEW,
        Typesetter::with_bundled_fonts(),
    );
    draw(&layout, None, None)?;
    println!("opening until the first frame: {:?}", started.elapsed());
    let started = Instant::now();
    layout.continue_in_background(&AtOnce, &(Arc::new(|| {}) as _));
    println!("laid out on one thread: {:?}", started.elapsed());
    let started = Instant::now();
    layout.take_finished();
    println!("taken over: {:?}", started.elapsed());
    for (name, row) in [("first", 0), ("middle", ROWS / 2), ("last", ROWS - 1)] {
        let position = Position::new(firsts[row], 0);
        type_letters(&mut layout, &format!("the {name} row"), position)?;
    }
    type_letters(&mut layout, "the text above", Position::new(above_id, 0))?;
    draw_selected(&mut layout, &firsts)
}

fn type_letters(
    layout: &mut DocumentLayout,
    name: &str,
    position: Position,
) -> Result<(), Box<dyn Error>> {
    layout.centre(position);
    for (what, typed) in [
        ("a letter", "x"),
        ("a line", "\u{2028}"),
        ("ten lines", TEN_LINES),
    ] {
        let mut updating = Vec::with_capacity(ROUNDS);
        let mut framing = Vec::with_capacity(ROUNDS);
        let mut most = [0; 5];
        for _ in 0..ROUNDS {
            let before = layout.document().clone();
            let transaction = edit::insert_text(&before, Selection::at(position), typed);
            let after = before.apply(&transaction)?;
            let done = counters(layout);
            let changes = Changes::of(&transaction);
            let started = Instant::now();
            layout.update(after, &changes);
            layout.reveal(position, 0.0, 0.0);
            updating.push(started.elapsed());
            let started = Instant::now();
            draw(layout, Some(position), None)?;
            framing.push(started.elapsed());
            for (most, (now, before)) in most.iter_mut().zip(counters(layout).iter().zip(done)) {
                *most = (*most).max(now - before);
            }
            layout.update(before, &changes);
        }
        println!(
            "{what} in {name}: layout {}, frame {}, at most {} paragraphs, {} rows, {} cells read, {} items and {} cells placed",
            summary(updating),
            summary(framing),
            most[0],
            most[1],
            most[2],
            most[3],
            most[4]
        );
    }
    Ok(())
}

fn with_one_column(mut node: Node) -> Node {
    node.attributes = node.attributes.with(attribute::COLUMNS, Some(1.into()));
    node
}

fn draw_selected(layout: &mut DocumentLayout, firsts: &[Id]) -> Result<(), Box<dyn Error>> {
    let document = layout.document().clone();
    let table = document.table_at(firsts[0]).ok_or("no table")?;
    let last = table.cells().last().ok_or("no cells")?;
    let selection = Selection {
        anchor: Position::new(firsts[0], 0),
        caret: document.start_of_cell(last.id).ok_or("no text")?,
    };
    layout.centre(Position::new(firsts[ROWS / 2], 0));
    let mut framing = Vec::with_capacity(ROUNDS);
    for _ in 0..ROUNDS {
        let started = Instant::now();
        draw(layout, None, Some(selection))?;
        framing.push(started.elapsed());
    }
    println!("the whole table selected: frame {}", summary(framing));
    Ok(())
}

fn counters(layout: &DocumentLayout) -> [u64; 5] {
    [
        layout.paragraphs_laid_out(),
        layout.rows_measured(),
        layout.cells_read(),
        layout.items_placed(),
        layout.cells_placed(),
    ]
}

fn draw(
    layout: &DocumentLayout,
    position: Option<Position>,
    selection: Option<Selection>,
) -> Result<(), String> {
    let palette = Palette {
        page: Color::WHITE,
        text: Color::BLACK,
        caret: Color::BLACK,
        selection: Color::rgb(180, 200, 255),
        matches: Color::rgb(255, 230, 120),
        unknown_words: Color::BLACK,
        line_numbers: Color::rgb(120, 120, 120),
    };
    let caret = position.map(|position| Caret {
        position,
        shape: CaretShape::Bar,
        thickness: 2.0,
    });
    let frame = layout.frame(&FrameRequest {
        origin: Point { x: 100.0, y: 0.0 },
        scale: 1.5,
        palette: &palette,
        overlays: Overlays {
            caret,
            selection,
            ..Overlays::default()
        },
    });
    if frame.layer(Layer::Text).glyphs.len() < COLUMNS {
        return Err("the frame has too little text".to_owned());
    }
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
