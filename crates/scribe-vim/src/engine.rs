mod command_line;
mod moving;
mod normal;
mod visual;

use crate::command::Find;
use crate::hints::{Hint, hints_after};
use crate::host::Host;
use crate::keys::{ESCAPE, control};
use crate::leader::{Leader, LeaderStep};
use crate::mode::Mode;
use crate::motions::DISPLAY_LINES_OPTION;
use crate::places::Places;
use crate::view::View;
use crate::windows::{WINDOW_PREFIX, window_command};
use scribe_core::{Id, Position, Selection, Transaction};
use std::collections::{BTreeMap, HashMap};

const ONE_COMMAND: char = control('o');
const DELETE_WORD: char = control('w');
const EDITS_ARE_MISSING: &str = "Vim commands that change the text are not available yet";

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
    leader: Leader,
    is_in_leader: bool,
    document: Option<Id>,
    places: HashMap<Option<Id>, Places>,
}

impl Engine {
    pub fn feed(&mut self, host: &mut dyn Host, key: char) -> bool {
        let Some(mut view) = View::of(host) else {
            return false;
        };
        let was_paused = self.resumed.is_some();
        let consumed = self.feed_mode(&mut view, key);
        let is_finished = self.pending.is_empty() && !self.is_in_leader && !self.is_choosing();
        if was_paused && is_finished {
            self.resume_typing(&mut view);
        }
        consumed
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

    pub fn set_leader(&mut self, key: Option<char>) {
        self.leader.key = key;
    }

    pub fn leader(&self) -> Option<char> {
        self.leader.key
    }

    pub fn bind_leader(&mut self, sequence: &str, command: &str) {
        self.leader.bind(sequence, command);
    }

    pub fn name_leader_group(&mut self, sequence: &str, label: &str) {
        self.leader.name_group(sequence, label);
    }

    pub fn clear_leader_bindings(&mut self) {
        self.leader.clear();
    }

    pub fn leader_bindings(&self) -> &BTreeMap<String, String> {
        self.leader.bindings()
    }

    pub fn is_in_leader_sequence(&self) -> bool {
        self.is_in_leader
    }

    pub fn hints(&self, host: &dyn Host) -> Vec<Hint> {
        if self.mode != Mode::Normal && !self.mode.is_visual() {
            return Vec::new();
        }
        if self.is_in_leader {
            return self.leader.hints(&self.leader_sequence());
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

    fn feed_typing(&mut self, view: &mut View<'_>, key: char) -> bool {
        match key {
            ONE_COMMAND => {
                self.resumed = Some(self.mode);
                self.enter(Mode::Normal);
                true
            }
            DELETE_WORD => {
                self.explain_missing_edit(view);
                true
            }
            ESCAPE => {
                let position = view.before(view.cursor());
                self.enter(Mode::Normal);
                view.place_cursor(position);
                true
            }
            _ => false,
        }
    }

    fn resume_typing(&mut self, view: &mut View<'_>) {
        let resumed = self.resumed.take();
        if let Some(mode) = resumed.filter(|_| !self.mode.is_typing()) {
            let position = view.cursor();
            self.enter(mode);
            view.place_cursor(position);
        }
    }

    fn feed_shared(&mut self, view: &mut View<'_>, key: char) -> bool {
        if self.is_in_leader || (self.pending.is_empty() && self.leader.key == Some(key)) {
            self.feed_leader(view, key);
            return true;
        }
        match self.pending.as_slice() {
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
        let step = if key == ESCAPE {
            LeaderStep::Unknown
        } else {
            self.leader.step(&self.leader_sequence())
        };
        if step == LeaderStep::Waiting {
            return;
        }
        self.is_in_leader = false;
        self.pending.clear();
        if let LeaderStep::Run(command) = step {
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

    fn explain_missing_edit(&self, view: &mut View<'_>) {
        view.host.show_message(EDITS_ARE_MISSING);
    }
}

fn run_named(view: &mut View<'_>, command: &str) {
    if !view.host.run_command(command) {
        let message = format!("Unknown command: {command}");
        view.host.show_message(&message);
    }
    view.reload();
}
