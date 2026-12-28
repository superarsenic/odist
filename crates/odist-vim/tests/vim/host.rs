use odist_core::{
    Document, DocumentParts, History, Id, LogEntry, Node, Position, Selection, Text, Transaction,
    edit,
};
use odist_search::{CharRange, Options};
use odist_vim::{
    BACKSPACE, Direction, ENTER, Engine, Host, Mode, ScreenPlace, SearchQuery, parse_keys,
};
use std::collections::BTreeMap;
use std::sync::Arc;

const CURSOR: char = '|';
const SEARCHED: char = '#';

#[derive(Debug)]
pub struct TestHost {
    history: History,
    pub selection: Selection,
    pub display_line_length: u32,
    pub clipboard: Option<Document>,
    pub copied: Vec<String>,
    pub screen_lines: i32,
    pub half_page_lines: i32,
    pub is_split: bool,
    pub searches: Vec<Direction>,
    pub words: Vec<String>,
    pub query: SearchQuery,
    pub highlights_cleared: usize,
    pub commands: Vec<String>,
    pub messages: Vec<String>,
    pub chapters: Vec<String>,
    pub options: BTreeMap<String, bool>,
}

impl TestHost {
    pub fn new(marked: &str) -> Self {
        let mut caret = None;
        let nodes = marked
            .split('\n')
            .map(|line| {
                let node = Node::paragraph(Text::plain(&line.replacen(CURSOR, "", 1)));
                if let Some(at) = line.chars().position(|character| character == CURSOR) {
                    caret = Some(Position::new(node.id, at.try_into().unwrap()));
                }
                node
            })
            .collect();
        let mut host = Self::of(nodes);
        host.selection = Selection::at(caret.unwrap_or(host.at(0, 0)));
        host
    }

    pub fn of(nodes: Vec<Node>) -> Self {
        let document =
            Document::from_parts(DocumentParts::in_order(Id::generate(), nodes)).unwrap();
        Self::showing(document)
    }

    pub fn showing(document: Document) -> Self {
        let first = document.first_block().map_or(Id::NIL, |node| node.id);
        let first = Position::new(first, 0);
        Self {
            history: History::new(document, Id::generate(), Id::generate()),
            selection: Selection::at(first),
            display_line_length: 1000,
            clipboard: None,
            copied: Vec::new(),
            screen_lines: 5,
            half_page_lines: 3,
            is_split: false,
            searches: Vec::new(),
            words: Vec::new(),
            query: SearchQuery::default(),
            highlights_cleared: 0,
            commands: Vec::new(),
            messages: Vec::new(),
            chapters: Vec::new(),
            options: [
                ("number", true),
                ("ignorecase", false),
                ("displaylines", true),
            ]
            .map(|(name, is_on)| (name.to_owned(), is_on))
            .into(),
        }
    }

    pub fn wrapped(marked: &str, display_line_length: u32) -> Self {
        Self {
            display_line_length,
            ..Self::new(marked)
        }
    }

    pub fn at(&self, block: usize, offset: u32) -> Position {
        Position::new(self.document().block_at(block).unwrap().id, offset)
    }

    pub fn go_to(&mut self, block: usize, offset: u32) {
        self.selection = Selection::at(self.at(block, offset));
    }

    pub fn block(&self) -> usize {
        self.index_of(self.selection.caret)
    }

    pub fn selected(&self) -> ((usize, u32), (usize, u32)) {
        let place = |position: Position| (self.index_of(position), position.offset.0);
        (place(self.selection.anchor), place(self.selection.caret))
    }

    pub fn marked(&self) -> String {
        let caret = self.selection.caret;
        let lines: Vec<String> = self
            .document()
            .blocks()
            .map(|node| {
                let mut line: Vec<char> = node.text().unwrap().as_str().chars().collect();
                if node.id == caret.node {
                    line.insert(caret.offset.0 as usize, CURSOR);
                }
                line.into_iter().collect()
            })
            .collect();
        lines.join("\n")
    }

    pub fn document(&self) -> &Document {
        self.history.document()
    }

    pub fn edit(&mut self, engine: &mut Engine, change: impl Fn(&Document) -> Transaction) {
        let selection = self.selection;
        let transaction = self.commit(change(self.document())).unwrap();
        engine.follow_edit(&transaction);
        self.selection = selection;
    }

    fn type_key(&mut self, key: char) -> Option<Arc<Transaction>> {
        let (document, selection) = (self.document(), self.selection);
        let typing = match key {
            ENTER => edit::break_paragraph(document, selection, &edit::is_followed_by_body),
            BACKSPACE => edit::delete_backward(document, selection, 1),
            _ if key < ' ' => return None,
            _ => edit::insert_text(document, selection, &key.to_string()),
        };
        self.commit(typing)
    }

    fn applied(&mut self, entry: Option<LogEntry>) -> Option<Arc<Transaction>> {
        let transaction = entry?.transaction;
        if let Some(selection) = transaction.selection_after {
            self.selection = selection;
        }
        Some(transaction)
    }

    fn index_of(&self, position: Position) -> usize {
        self.document().block_index(position.node).unwrap()
    }

    fn length(&self, block: usize) -> u32 {
        self.document().block_at(block).unwrap().text_length()
    }

    fn beside(
        &self,
        position: Position,
        line: CharRange,
        direction: Direction,
    ) -> Option<Position> {
        let block = self.index_of(position);
        match direction {
            Direction::Forward if line.end.0 < self.length(block) => {
                Some(self.at(block, line.end.0))
            }
            Direction::Forward => {
                (block + 1 < self.document().block_count()).then(|| self.at(block + 1, 0))
            }
            Direction::Backward if line.start.0 > 0 => Some(self.at(block, line.start.0 - 1)),
            Direction::Backward => {
                let previous = block.checked_sub(1)?;
                Some(self.at(previous, self.length(previous)))
            }
        }
    }
}

impl Host for TestHost {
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
        let length = self.length(self.index_of(position));
        let inside = position.offset.0.min(length.saturating_sub(1));
        let start = inside / self.display_line_length * self.display_line_length;
        CharRange::new(start, (start + self.display_line_length).min(length))
    }

    fn display_line_move(&mut self, from: Position, lines: i32) -> Position {
        let direction = if lines > 0 {
            Direction::Forward
        } else {
            Direction::Backward
        };
        let column = from.offset.0 - self.display_line_at(from).start.0;
        let mut position = from;
        for _ in 0..lines.unsigned_abs() {
            let line = self.display_line_at(position);
            let Some(edge) = self.beside(position, line, direction) else {
                break;
            };
            let target = self.display_line_at(edge);
            let offset = (target.start.0 + column).min(target.end.0);
            position = Position::new(edge.node, offset);
        }
        position
    }

    fn column_move(&mut self, from: Position, columns: i32) -> Position {
        let last = i32::try_from(self.document().block_count()).unwrap() - 1;
        let block = i32::try_from(self.index_of(from)).unwrap() + columns;
        self.at(block.clamp(0, last).try_into().unwrap(), 0)
    }

    fn scroll_half_page(
        &mut self,
        from: Position,
        direction: Direction,
        lines: Option<u32>,
    ) -> Position {
        let lines = lines.map_or(self.half_page_lines, |lines| lines.try_into().unwrap());
        let sign = if direction == Direction::Forward {
            1
        } else {
            -1
        };
        self.display_line_move(from, sign * lines)
    }

    fn screen_line(&mut self, place: ScreenPlace, lines: u32) -> Position {
        let last = self.screen_lines - 1;
        let lines = i32::try_from(lines).unwrap();
        let line = match place {
            ScreenPlace::Top => lines.min(last),
            ScreenPlace::Middle => last / 2,
            ScreenPlace::Bottom => (last - lines).max(0),
        };
        self.display_line_move(self.at(0, 0), line)
    }

    fn commit(&mut self, transaction: Transaction) -> Option<Arc<Transaction>> {
        let entry = self.history.commit(transaction).unwrap();
        self.applied(entry)
    }

    fn undo(&mut self) -> Option<Arc<Transaction>> {
        let entry = self.history.undo(0).unwrap();
        self.applied(entry)
    }

    fn redo(&mut self) -> Option<Arc<Transaction>> {
        let entry = self.history.redo(0).unwrap();
        self.applied(entry)
    }

    fn begin_undo_step(&mut self) {
        self.history.begin_undo_step();
    }

    fn end_undo_step(&mut self) {
        self.history.end_undo_step();
    }

    fn show_copied(&mut self, copied: Selection) {
        let copied = edit::copy_fragment(self.document(), copied);
        self.copied.push(copied.plain_text());
    }

    fn write_clipboard(&mut self, fragment: &Document) {
        self.clipboard = Some(fragment.clone());
    }

    fn read_clipboard(&mut self) -> Option<Document> {
        self.clipboard.clone()
    }

    fn open_search(&mut self, direction: Direction) {
        self.searches.push(direction);
    }

    fn repeat_search(&mut self, from: Position, reversed: bool, count: u32) -> Option<Position> {
        let first = self.document().block_at(0)?;
        let matches = first.text()?.as_str().chars().zip(0..);
        let places = matches
            .filter(|(character, _)| *character == SEARCHED)
            .map(|(_, at)| at);
        let nth = count as usize - 1;
        let found = if reversed {
            let before: Vec<u32> = places.filter(|at| *at < from.offset.0).collect();
            before.into_iter().rev().nth(nth)
        } else {
            places.filter(|at| *at > from.offset.0).nth(nth)
        };
        Some(Position::new(first.id, found?))
    }

    fn last_search(&self) -> SearchQuery {
        self.query.clone()
    }

    fn search_options(&self) -> Options {
        Options::default()
    }

    fn set_last_search(&mut self, query: SearchQuery, direction: Direction) {
        self.words.push(query.pattern.clone());
        self.query = query;
        self.searches.push(direction);
    }

    fn clear_search_highlight(&mut self) {
        self.highlights_cleared += 1;
    }

    fn run_command(&mut self, id: &str) -> bool {
        self.commands.push(id.to_owned());
        let look = match id {
            "editor.format.bold" => odist_core::Look::BOLD,
            "editor.format.italic" => odist_core::Look::ITALIC,
            _ => return id != "missing.command",
        };
        let formatting = edit::toggle_look(self.document(), self.selection, look);
        self.commit(formatting);
        id != "missing.command"
    }

    fn show_message(&mut self, message: &str) {
        self.messages.push(message.to_owned());
    }

    fn is_split(&self) -> bool {
        self.is_split
    }

    fn open_chapter(&mut self, name: &str) -> bool {
        self.chapters.push(name.to_owned());
        name != "missing"
    }

    fn option(&self, name: &str) -> Option<bool> {
        self.options.get(name).copied()
    }

    fn set_option(&mut self, name: &str, enabled: bool) {
        self.options.insert(name.to_owned(), enabled);
    }
}

pub fn run(host: &mut TestHost, engine: &mut Engine, keys: &str) -> String {
    for key in parse_keys(keys) {
        press(host, engine, key);
    }
    host.marked()
}

pub fn press(host: &mut TestHost, engine: &mut Engine, key: char) {
    if engine.feed(host, key) {
        return;
    }
    if engine.mode() == Mode::Insert {
        if let Some(transaction) = host.type_key(key) {
            engine.follow_edit(&transaction);
        }
    } else {
        engine.type_over(host, &key.to_string());
    }
}

pub type Case<'c> = (&'c str, &'c str, &'c str);

pub fn check(cases: &[Case<'_>]) {
    check_wrapped(1000, cases);
}

pub fn check_wrapped(display_line_length: u32, cases: &[Case<'_>]) {
    check_ending_in(Mode::Normal, display_line_length, cases);
}

pub fn check_ending_in(mode: Mode, display_line_length: u32, cases: &[Case<'_>]) {
    for (initial, keys, expected) in cases {
        let mut host = TestHost::wrapped(initial, display_line_length);
        let mut engine = Engine::default();
        let result = run(&mut host, &mut engine, keys);
        assert_eq!(
            result, *expected,
            "{initial:?} after {keys}: {:?}",
            host.messages
        );
        assert_eq!(engine.mode(), mode, "{initial:?} after {keys}");
    }
}
