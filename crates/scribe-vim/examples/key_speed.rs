#![forbid(unsafe_code)]

use scribe_core::edit;
use scribe_core::{
    Document, DocumentParts, History, Id, LogEntry, Node, Position, Selection, Text, Transaction,
};
use scribe_search::{CharRange, Options};
use scribe_vim::{Direction, Engine, Host, ScreenPlace, SearchQuery, parse_keys};
use std::error::Error;
use std::sync::Arc;
use std::time::{Duration, Instant};

const PARAGRAPHS: usize = 10_000;
const REPETITIONS: usize = 200;
const LINE_LENGTH: u32 = 80;
const SENTENCE: &str = "The lighthouse keeper counted the ships, as she did every evening. ";

type Failure = Box<dyn Error>;

struct Chapter {
    history: History,
    selection: Selection,
}

impl Chapter {
    fn new() -> Result<Self, Failure> {
        let nodes = (0..PARAGRAPHS)
            .map(|_| Node::paragraph(Text::plain(&SENTENCE.repeat(4))))
            .collect();
        let document = Document::from_parts(DocumentParts::in_order(Id::generate(), nodes))?;
        let middle = document
            .block_at(PARAGRAPHS / 2)
            .ok_or("the chapter is too short")?;
        Ok(Self {
            selection: Selection::at(Position::new(middle.id, 30)),
            history: History::new(document, Id::generate(), Id::generate()),
        })
    }

    fn length(&self, node: Id) -> u32 {
        self.history
            .document()
            .node(node)
            .map_or(0, |node| node.text_length())
    }

    fn applied(&mut self, entry: Option<LogEntry>) -> Option<Arc<Transaction>> {
        let transaction = entry?.transaction;
        self.selection = transaction.selection_after.unwrap_or(self.selection);
        Some(transaction)
    }
}

impl Host for Chapter {
    fn document(&self) -> Document {
        self.history.document().clone()
    }

    fn selection(&self) -> Selection {
        self.selection
    }

    fn set_selection(&mut self, selection: Selection) {
        self.selection = selection;
    }

    fn display_line_at(&mut self, position: Position) -> CharRange {
        let length = self.length(position.node);
        let start = position.offset.0.min(length.saturating_sub(1)) / LINE_LENGTH * LINE_LENGTH;
        CharRange::new(start, (start + LINE_LENGTH).min(length))
    }

    fn display_line_move(&mut self, from: Position, lines: i32) -> Position {
        let document = self.history.document();
        let beside = if lines > 0 {
            document.next_block(from.node)
        } else {
            document.previous_block(from.node)
        };
        beside.map_or(from, |node| {
            Position::new(node.id, from.offset.0.min(node.text_length()))
        })
    }

    fn column_move(&mut self, from: Position, _columns: i32) -> Position {
        from
    }

    fn scroll_half_page(
        &mut self,
        from: Position,
        _direction: Direction,
        _lines: Option<u32>,
    ) -> Position {
        from
    }

    fn screen_line(&mut self, _place: ScreenPlace, _lines: u32) -> Position {
        self.selection.caret
    }

    fn commit(&mut self, transaction: Transaction) -> Option<Arc<Transaction>> {
        let entry = self.history.commit(transaction).ok()?;
        self.applied(entry)
    }

    fn undo(&mut self) -> Option<Arc<Transaction>> {
        let entry = self.history.undo(0).ok()?;
        self.applied(entry)
    }

    fn redo(&mut self) -> Option<Arc<Transaction>> {
        let entry = self.history.redo(0).ok()?;
        self.applied(entry)
    }

    fn write_clipboard(&mut self, _fragment: &Document) {}

    fn read_clipboard(&mut self) -> Option<Document> {
        None
    }

    fn open_search(&mut self, _direction: Direction) {}

    fn repeat_search(&mut self, _from: Position, _reversed: bool, _count: u32) -> Option<Position> {
        None
    }

    fn last_search(&self) -> SearchQuery {
        SearchQuery::default()
    }

    fn search_options(&self) -> Options {
        Options::default()
    }

    fn set_last_search(&mut self, _query: SearchQuery, _direction: Direction) {}

    fn clear_search_highlight(&mut self) {}

    fn run_command(&mut self, _id: &str) -> bool {
        false
    }

    fn show_message(&mut self, _message: &str) {}
}

struct Keys {
    prepared: &'static str,
    measured: &'static str,
}

const KEYS: [Keys; 8] = [
    Keys::after("", "j"),
    Keys::after("", "w"),
    Keys::after("", "}"),
    Keys::after("G", "gg"),
    Keys::after("gg", "G"),
    Keys::after("G", "<C-o>"),
    Keys::after("", "vip"),
    Keys::after("G", ":1<CR>"),
];

impl Keys {
    const fn after(prepared: &'static str, measured: &'static str) -> Self {
        Self { prepared, measured }
    }
}

fn main() -> Result<(), Failure> {
    for keys in &KEYS {
        let warm = summary(times(keys, None)?)?;
        let letter = summary(times(keys, Some("x"))?)?;
        let enter = summary(times(keys, Some("\n"))?)?;
        let name = keys.measured;
        println!("{name}: {warm}; after a letter: {letter}; after Enter: {enter}");
    }
    Ok(())
}

fn times(keys: &Keys, typed: Option<&str>) -> Result<Vec<Duration>, Failure> {
    let mut chapter = Chapter::new()?;
    let start = chapter.selection;
    let mut times = Vec::with_capacity(REPETITIONS);
    for _ in 0..REPETITIONS {
        let mut engine = Engine::default();
        chapter.selection = start;
        engine.feed_all(&mut chapter, &parse_keys(keys.prepared));
        if let Some(typed) = typed {
            let selection = chapter.selection;
            let edit = edit::insert_text(chapter.history.document(), start, typed);
            let transaction = chapter.commit(edit).ok_or("nothing was changed")?;
            engine.follow_edit(&transaction);
            chapter.selection = selection;
        }
        let measured = parse_keys(keys.measured);
        let before = chapter.selection;
        let started = Instant::now();
        engine.feed_all(&mut chapter, &measured);
        times.push(started.elapsed());
        if chapter.selection == before {
            return Err(format!("{} did nothing", keys.measured).into());
        }
    }
    Ok(times)
}

fn summary(mut times: Vec<Duration>) -> Result<String, Failure> {
    times.sort();
    let median = times.get(times.len() / 2).ok_or("nothing was measured")?;
    let slowest = times.last().ok_or("nothing was measured")?;
    Ok(format!("median {median:.1?}, slowest {slowest:.1?}"))
}
