use crate::Direction;
use odist_core::{Document, Position, Selection, StyleRef, Transaction, edit};
use odist_search::{CharRange, Options};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScreenPlace {
    Top,
    Middle,
    Bottom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Passage {
    NotKept,
    Nowhere,
    Here(Position),
    Elsewhere,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchQuery {
    pub pattern: String,
    pub options: Options,
}

pub trait Host {
    fn document(&self) -> Document;
    fn selection(&self) -> Selection;
    fn set_selection(&mut self, selection: Selection);

    fn display_line_at(&mut self, position: Position) -> CharRange;
    fn display_line_move(&mut self, from: Position, lines: i32) -> Position;
    fn column_move(&mut self, from: Position, columns: i32) -> Position;
    fn scroll_half_page(
        &mut self,
        from: Position,
        direction: Direction,
        lines: Option<u32>,
    ) -> Position;
    fn screen_line(&mut self, place: ScreenPlace, lines: u32) -> Position;

    fn scroll_line_to(&mut self, _place: ScreenPlace) {}

    fn commit(&mut self, transaction: Transaction) -> Option<Arc<Transaction>>;
    fn write(&mut self, text: &str) -> Option<Arc<Transaction>> {
        let typing = edit::insert_text(&self.document(), self.selection(), text);
        self.commit(typing)
    }

    fn follow_typed(&mut self, _text: &str) -> Option<Arc<Transaction>> {
        None
    }

    fn leaves_signs(&self) -> bool {
        false
    }

    fn undo(&mut self) -> Option<Arc<Transaction>>;
    fn redo(&mut self) -> Option<Arc<Transaction>>;

    fn begin_undo_step(&mut self) {}
    fn end_undo_step(&mut self) {}

    fn show_copied(&mut self, _copied: Selection) {}
    fn write_clipboard(&mut self, fragment: &Document);
    fn read_clipboard(&mut self) -> Option<Document>;

    fn open_search(&mut self, direction: Direction);
    fn repeat_search(&mut self, from: Position, reversed: bool, count: u32) -> Option<Position>;
    fn last_search(&self) -> SearchQuery;
    fn search_options(&self) -> Options;
    fn set_last_search(&mut self, query: SearchQuery, direction: Direction);
    fn clear_search_highlight(&mut self);

    fn unknown_word_from(
        &self,
        _from: Position,
        _direction: Direction,
        _count: u32,
    ) -> Option<Position> {
        None
    }

    fn run_command(&mut self, id: &str) -> bool;
    fn show_message(&mut self, message: &str);

    fn heading_level(&self, style: StyleRef) -> u8 {
        style.heading_level()
    }

    fn styled_indent(&self, _style: StyleRef) -> f64 {
        0.0
    }

    fn is_followed_by_body(&self, style: StyleRef) -> bool {
        edit::is_followed_by_body(style)
    }

    fn is_split(&self) -> bool {
        false
    }

    fn leave_place(&mut self, _from: Position) {}

    fn step_through_places(&mut self, _direction: Direction, _count: u32) -> Passage {
        Passage::NotKept
    }

    fn open_link(&mut self) -> bool {
        false
    }

    fn open_chapter(&mut self, _name: &str) -> bool {
        false
    }

    fn option(&self, _name: &str) -> Option<bool> {
        None
    }

    fn set_option(&mut self, _name: &str, _enabled: bool) {}
}
