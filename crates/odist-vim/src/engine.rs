mod cells;
mod command_line;
mod editing;
mod global;
mod mapping;
mod moving;
mod normal;
mod operating;
mod putting;
mod replaying;
mod substituting;
mod surrounding;
mod typing;
mod visual;

use crate::command::{Find, REGISTER_PREFIX};
use crate::hints::{hints_after, takes_character};
use crate::host::Host;
use crate::keys::{ESCAPE, control, key_of};
use crate::mappings::Mappings;
use crate::mode::Mode;
use crate::motions::DISPLAY_LINES_OPTION;
use crate::places::Places;
use crate::registers::Registers;
use crate::view::View;
use crate::windows::{WINDOW_PREFIX, window_command};
use odist_commands::{Hint, KeyPress, Leader, LeaderStep};
use odist_core::{Id, Position, Selection, TableExtent, Transaction};
use replaying::{Recording, Replay, TypedSearch};
use std::collections::HashMap;
use std::sync::Arc;
use typing::{Change, ReplaceStep};

const ONE_COMMAND: char = control('o');
const DELETE_WORD: char = control('w');

#[derive(Clone, Debug, Default)]
pub struct Engine {
    mode: Mode,
    pending: Vec<char>,
    command_line: String,
    register: Option<char>,
    resumed: Option<Mode>,
    last_find: Option<Find>,
    visual: Option<Selection>,
    shown_selection: Option<Selection>,
    visual_extent: Option<TableExtent>,
    registers: Registers,
    leader: Leader,
    is_in_leader: bool,
    document: Option<Id>,
    places: HashMap<Option<Id>, Places>,
    recording: Option<Change>,
    last_change: Option<Change>,
    is_repeating: bool,
    replaced: Vec<ReplaceStep>,
    recording_macro: Option<Recording>,
    replay: Replay,
    typed_search: Option<TypedSearch>,
    named_command: Option<(char, String)>,
    operator_command: Option<Arc<str>>,
    keeps_selection: bool,
    mappings: Arc<Mappings>,
    typed_ahead: Vec<char>,
    mapped_in_a_row: usize,
}

impl Engine {
    pub fn feed(&mut self, host: &mut dyn Host, key: char) -> bool {
        let Some(mut view) = View::of(host) else {
            return false;
        };
        self.begin_keys();
        let was_recording = self.recording_macro.is_some();
        self.typed_ahead.push(key);
        let consumed = self.take_typed(&mut view, false);
        if was_recording {
            self.note_key(key, consumed);
        }
        consumed
    }

    fn feed_step(&mut self, view: &mut View<'_>, key: char) -> bool {
        if self.feed_named_command(view, key) {
            return true;
        }
        let was_paused = self.resumed.is_some();
        let consumed = self.feed_mode(view, key);
        let is_finished = self.pending.is_empty() && !self.is_in_leader && !self.is_choosing();
        if was_paused && is_finished {
            self.resume_typing(view);
        }
        consumed
    }

    pub fn press(&mut self, host: &mut dyn Host, press: &KeyPress) -> bool {
        if let Some(key) = key_of(press, self.expects_text()) {
            return self.feed(host, key);
        }
        if !self.typed_ahead.is_empty() {
            self.time_is_up(host);
        }
        false
    }

    pub fn feed_all(&mut self, host: &mut dyn Host, keys: &[char]) {
        for key in keys {
            self.feed(host, *key);
        }
    }

    pub fn reset(&mut self, host: &mut dyn Host) {
        self.enter(Mode::Normal);
        self.is_in_leader = false;
        self.resumed = None;
        self.recording = None;
        self.recording_macro = None;
        self.named_command = None;
        self.typed_ahead.clear();
        self.replaced.clear();
        self.register = None;
        self.command_line.clear();
        if let Some(mut view) = View::of(host) {
            self.clamp(&mut view);
        }
    }

    pub fn follow_host_selection(&mut self, host: &mut dyn Host) {
        if let Some(mut view) = View::of(host) {
            self.follow_selection(&mut view);
        }
    }

    pub fn follow_edit(&mut self, transaction: &Transaction) {
        self.replaced.clear();
        self.places().follow(transaction);
    }

    pub fn show_document(&mut self, document: Id) {
        self.document = Some(document);
    }

    pub fn remember_place(&mut self, host: &mut dyn Host) {
        if let Some(mut view) = View::of(host) {
            let from = view.cursor();
            self.leave_for_jump(&mut view, from);
        }
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn pending_keys(&self) -> &[char] {
        &self.pending
    }

    pub fn command_line(&self) -> &str {
        &self.command_line
    }

    pub fn set_leader(&mut self, leader: Leader) {
        self.leader = leader;
    }

    pub fn leader(&self) -> &Leader {
        &self.leader
    }

    pub fn expects_text(&self) -> bool {
        match self.mode {
            Mode::Insert | Mode::Replace | Mode::CommandLine => true,
            _ if self.is_in_leader => false,
            _ if matches!(self.pending.as_slice(), [REGISTER_PREFIX, _]) => false,
            _ => self.pending.last().is_some_and(|key| takes_character(*key)),
        }
    }

    pub fn is_idle(&self) -> bool {
        self.mode == Mode::Normal
            && self.pending.is_empty()
            && self.typed_ahead.is_empty()
            && !self.is_in_leader
            && self.resumed.is_none()
    }

    pub fn is_in_leader_sequence(&self) -> bool {
        self.is_in_leader
    }

    pub fn hints(&self, host: &dyn Host) -> Vec<Hint> {
        if self.mode != Mode::Normal && !self.mode.is_visual() {
            return Vec::new();
        }
        if self.is_in_leader {
            let mut hints = self.leader.hints(&self.leader_sequence());
            let mode = self.mode_of_leader(host);
            self.mappings.add_hints(mode, &self.pending, &mut hints);
            return hints;
        }
        let uses_display_lines = host.option(DISPLAY_LINES_OPTION).unwrap_or(true);
        hints_after(&self.pending, self.mode, uses_display_lines)
    }

    fn feed_mode(&mut self, view: &mut View<'_>, key: char) -> bool {
        self.follow_selection(view);
        match self.mode {
            Mode::Normal => {
                let starts_command = self.pending.is_empty() && !self.is_in_leader;
                if starts_command && self.leader.key != Some(key) {
                    self.adopt_selection(view);
                }
                if self.mode == Mode::Visual {
                    self.feed_visual(view, key)
                } else {
                    self.feed_normal(view, key)
                }
            }
            Mode::Insert | Mode::Replace => self.feed_typing(view, key),
            Mode::Visual | Mode::VisualLine | Mode::VisualCells => self.feed_visual(view, key),
            Mode::CommandLine => self.feed_command_line(view, key),
        }
    }

    fn feed_shared(&mut self, view: &mut View<'_>, key: char) -> bool {
        if self.is_in_leader || (self.pending.is_empty() && self.leader.key == Some(key)) {
            self.feed_leader(view, key);
            return true;
        }
        match self.pending.as_slice() {
            [] if self.is_recording_stopped_by(key) => self.stop_recording(),
            [] if key == WINDOW_PREFIX => self.pending.push(key),
            [WINDOW_PREFIX] => {
                self.pending.clear();
                if let Some(command) = window_command(key) {
                    view.host.run_command(command);
                    view.reload();
                }
            }
            _ => return false,
        }
        true
    }

    fn feed_leader(&mut self, view: &mut View<'_>, key: char) {
        if !self.is_in_leader {
            self.is_in_leader = true;
            self.pending = vec![key];
            return;
        }
        self.pending.push(key);
        if key == ESCAPE {
            self.is_in_leader = false;
            self.pending.clear();
            return;
        }
        let mode = self.mode_of_leader(view.host);
        let is_mapped = self.mappings.exactly(mode, &self.pending).is_some();
        let continues = self.mappings.has_longer(mode, &self.pending)
            || (!is_mapped && self.leader.step(&self.leader_sequence()) == LeaderStep::Waiting);
        if !continues {
            self.end_leader(view);
        }
    }

    fn end_leader(&mut self, view: &mut View<'_>) {
        let mode = self.mode_of_leader(view.host);
        let mapping = self.mappings.exactly(mode, &self.pending).cloned();
        let step = self.leader.step(&self.leader_sequence());
        let keys = std::mem::take(&mut self.pending);
        self.is_in_leader = false;
        if let Some(mapping) = mapping {
            self.start_mapping(view, &keys, &mapping);
        } else if let LeaderStep::Run(command) = step {
            run_named(view, &command);
            self.follow_selection(view);
        }
    }

    fn leader_sequence(&self) -> String {
        self.pending.iter().skip(1).collect()
    }

    fn follow_selection(&mut self, view: &mut View<'_>) {
        if self.mode.is_visual() && self.shown_selection != Some(view.host.selection()) {
            self.enter(Mode::Normal);
            self.is_in_leader = false;
            self.adopt_selection(view);
        }
    }

    fn adopt_selection(&mut self, view: &View<'_>) {
        let selection = view.host.selection();
        if selection.is_empty() {
            return;
        }
        let Selection { anchor, caret } = selection;
        self.enter(Mode::Visual);
        self.visual = Some(if view.page.is_before(caret, anchor) {
            Selection {
                anchor: view.before(anchor),
                caret,
            }
        } else {
            Selection {
                anchor,
                caret: view.before(caret),
            }
        });
        self.shown_selection = Some(selection);
    }

    fn enter(&mut self, mode: Mode) {
        self.mode = mode;
        self.visual_extent = None;
        self.pending.clear();
    }

    fn enter_insert(&mut self, view: &mut View<'_>, position: Position) {
        self.enter(Mode::Insert);
        view.place_cursor(position);
    }

    fn clamp(&self, view: &mut View<'_>) {
        if self.mode.is_typing() {
            return;
        }
        let position = view.cursor();
        let clamped = self.clamped(view, position);
        if clamped != position || !view.host.selection().is_empty() {
            view.place_cursor(clamped);
        }
    }

    fn clamped(&self, view: &View<'_>, position: Position) -> Position {
        if self.may_stand_after_text() {
            let length = view.page.length(view.page.index_of(position.node));
            Position::new(position.node, position.offset.0.min(length))
        } else {
            view.on_character(position)
        }
    }

    fn may_stand_after_text(&self) -> bool {
        self.resumed.is_some() && !self.mode.is_visual()
    }

    fn is_choosing(&self) -> bool {
        self.mode.is_visual() || self.mode == Mode::CommandLine
    }
}

fn run_named(view: &mut View<'_>, command: &str) {
    if !view.host.run_command(command) {
        let message = format!("Unknown command: {command}");
        view.host.show_message(&message);
    }
    view.reload();
}
