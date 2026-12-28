use super::{Engine, run_named};
use crate::host::SearchQuery;
use crate::keys::{BACKSPACE, COMMAND, ENTER, ESCAPE, OPERATOR, parse_keys, written_keys};
use crate::mode::Mode;
use crate::view::View;
use crate::{Direction, registers::is_macro_name};
use odist_core::LINE_BREAK;
use std::sync::Arc;
use std::time::{Duration, Instant};

const REPEAT_LAST: char = '@';
const MOST_NESTED: usize = 200;
const LONGEST_REPLAY: Duration = Duration::from_secs(3);
const TOO_LONG: &str = "Stopped after 3 seconds";
const TOO_DEEP: &str = "The macro starts itself too often";

#[derive(Clone, Debug)]
pub struct Recording {
    name: char,
    keys: Vec<char>,
}

#[derive(Clone, Debug)]
struct Replayed {
    keys: Arc<[char]>,
    next: usize,
    times: u32,
    is_mapped: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Replay {
    waiting: Vec<Replayed>,
    has_failed: bool,
    last_played: Option<char>,
    ends_at: Option<Instant>,
}

#[derive(Clone, Debug)]
pub struct TypedSearch {
    direction: Direction,
    pattern: String,
}

impl Replay {
    fn next_key(&mut self) -> Option<(char, bool)> {
        loop {
            let replayed = self.waiting.last_mut()?;
            let is_mapped = replayed.is_mapped;
            let key = replayed.keys.get(replayed.next).copied();
            replayed.next += 1;
            if replayed.next >= replayed.keys.len() {
                replayed.next = 0;
                replayed.times = replayed.times.saturating_sub(1);
                if replayed.times == 0 {
                    self.waiting.pop();
                }
            }
            if let Some(key) = key {
                return Some((key, is_mapped));
            }
        }
    }

    fn stop(&mut self) {
        self.waiting.clear();
    }
}

impl Engine {
    pub fn recorded_macro(&self) -> Option<char> {
        self.recording_macro.as_ref().map(|macro_| macro_.name)
    }

    pub fn note_search(&mut self, pattern: Option<&str>) {
        if let Some(recording) = &mut self.recording_macro {
            match pattern {
                Some(pattern) => {
                    recording.keys.extend(pattern.chars());
                    recording.keys.push(ENTER);
                }
                None => recording.keys.push(ESCAPE),
            }
        }
    }

    pub fn note_command(&mut self, id: &str) {
        if let Some(recording) = &mut self.recording_macro {
            recording.keys.push(COMMAND);
            recording.keys.extend(id.chars());
            recording.keys.push(ENTER);
        }
    }

    pub(super) fn note_key(&mut self, key: char, is_used: bool) {
        let is_text = key >= ' ' || matches!(key, ENTER | BACKSPACE);
        if let Some(recording) = &mut self.recording_macro
            && (is_used || is_text)
        {
            recording.keys.push(key);
        }
    }

    pub(super) fn is_recording_stopped_by(&self, key: char) -> bool {
        key == 'q' && self.recording_macro.is_some() && !self.is_replaying()
    }

    pub(super) fn record_macro(&mut self, name: char) {
        if !self.is_replaying() && is_macro_name(name) {
            self.recording_macro = Some(Recording {
                name,
                keys: Vec::new(),
            });
        }
    }

    pub(super) fn stop_recording(&mut self) {
        if let Some(Recording { name, keys }) = self.recording_macro.take() {
            self.registers.keep_macro(name, &written_keys(&keys));
        }
    }

    pub(super) fn play_macro(&mut self, view: &mut View<'_>, name: char, count: u32) {
        let name = if name == REPEAT_LAST {
            self.replay.last_played
        } else {
            Some(name)
        };
        let Some(name) = name else {
            view.host.show_message("No macro was played before");
            self.fail();
            return;
        };
        let held = self.registers.to_put(view.host, Some(name));
        let Some(held) = held else {
            self.fail();
            return;
        };
        self.replay.last_played = Some(name);
        let text = held.fragment.plain_text().replace(['\n', LINE_BREAK], "\r");
        self.play_keys(view, parse_keys(&text), count, true);
    }

    pub(super) fn next_mapped_key(&mut self) -> Option<char> {
        if !self.replay.waiting.last()?.is_mapped {
            return None;
        }
        self.replay.next_key().map(|(key, _)| key)
    }

    pub(super) fn play_keys(
        &mut self,
        view: &mut View<'_>,
        keys: Vec<char>,
        times: u32,
        is_mapped: bool,
    ) {
        if keys.is_empty() || times == 0 {
            return;
        }
        if self.replay.waiting.len() >= MOST_NESTED {
            view.host.show_message(TOO_DEEP);
            self.fail();
            return;
        }
        self.replay.waiting.push(Replayed {
            keys: keys.into(),
            next: 0,
            times,
            is_mapped,
        });
    }

    pub(super) fn fail(&mut self) {
        self.replay.has_failed = true;
    }

    pub(super) fn begin_keys(&mut self) {
        self.replay.has_failed = false;
    }

    pub(super) fn is_replaying(&self) -> bool {
        self.replay.ends_at.is_some()
    }

    pub(super) fn has_failed(&self) -> bool {
        self.replay.has_failed
    }

    pub(super) fn play_waiting(&mut self, view: &mut View<'_>) {
        if !self.replay.waiting.is_empty() {
            self.as_one_step(view, Self::play_to_the_end);
        }
    }

    pub(super) fn play_now(&mut self, view: &mut View<'_>, keys: Vec<char>, is_mapped: bool) {
        let waiting = std::mem::take(&mut self.replay.waiting);
        self.play_keys(view, keys, 1, is_mapped);
        self.play_to_the_end(view);
        self.return_to_normal(view);
        self.replay.waiting = waiting;
    }

    pub(super) fn as_one_step(
        &mut self,
        view: &mut View<'_>,
        act: impl FnOnce(&mut Self, &mut View<'_>),
    ) {
        if self.is_replaying() {
            act(self, view);
            return;
        }
        self.replay.ends_at = Some(Instant::now() + LONGEST_REPLAY);
        let is_a_step = !self.mode.is_typing();
        if is_a_step {
            view.host.begin_undo_step();
        }
        act(self, view);
        if is_a_step {
            view.host.end_undo_step();
        }
        self.replay.ends_at = None;
        if let Some(search) = self.typed_search.take().filter(|_| !self.has_failed()) {
            view.host.open_search(search.direction);
        }
    }

    pub(super) fn is_out_of_time(&mut self, view: &mut View<'_>) -> bool {
        let is_late = self.replay.ends_at.is_some_and(|end| Instant::now() > end);
        if is_late {
            view.host.show_message(TOO_LONG);
            self.fail();
        }
        is_late
    }

    fn play_to_the_end(&mut self, view: &mut View<'_>) {
        while let Some((key, is_mapped)) = self.replay.next_key() {
            if self.is_out_of_time(view) {
                self.return_to_normal(view);
            }
            if !self.replay.has_failed {
                self.play_key(view, key, is_mapped);
            }
            if self.replay.has_failed {
                self.replay.stop();
            }
        }
    }

    fn return_to_normal(&mut self, view: &mut View<'_>) {
        self.is_in_leader = false;
        self.named_command = None;
        self.typed_search = None;
        self.resumed = None;
        if self.mode.is_typing() {
            self.leave_typing(view);
        } else if self.mode != Mode::Normal || !self.pending.is_empty() {
            self.command_line.clear();
            self.enter(Mode::Normal);
            let cursor = view.cursor();
            view.place_cursor(cursor);
            self.clamp(view);
        }
    }

    fn play_key(&mut self, view: &mut View<'_>, key: char, is_mapped: bool) {
        if self.typed_search.is_some() {
            self.type_in_search(view, key);
        } else if is_mapped {
            self.play_mapped(view, key);
        } else {
            self.play_unmapped(view, key);
        }
    }

    pub(super) fn play_unmapped(&mut self, view: &mut View<'_>, key: char) {
        if !self.feed_unmapped(view, key) && self.mode.is_typing() {
            self.type_again(view, key);
        }
    }

    pub(super) fn search_for(&mut self, view: &mut View<'_>, direction: Direction) {
        if self.is_replaying() {
            self.typed_search = Some(TypedSearch {
                direction,
                pattern: String::new(),
            });
        } else {
            view.host.open_search(direction);
        }
    }

    fn type_in_search(&mut self, view: &mut View<'_>, key: char) {
        let Some(mut search) = self.typed_search.take() else {
            return;
        };
        match key {
            ESCAPE => return,
            ENTER => {
                self.finish_search(view, search);
                return;
            }
            BACKSPACE => drop(search.pattern.pop()),
            _ => search.pattern.push(key),
        }
        self.typed_search = Some(search);
    }

    fn finish_search(&mut self, view: &mut View<'_>, search: TypedSearch) {
        let TypedSearch { direction, pattern } = search;
        let query = if pattern.is_empty() {
            view.host.last_search()
        } else {
            SearchQuery {
                pattern,
                options: view.host.search_options(),
            }
        };
        view.host.set_last_search(query, direction);
        let from = view.cursor();
        match view.host.repeat_search(from, false, 1) {
            Some(found) => {
                self.leave_for_jump(view, from);
                view.place_cursor(found);
                self.clamp(view);
            }
            None => self.fail(),
        }
    }

    fn run_line(&mut self, view: &mut View<'_>, line: &str) {
        let is_command = line.starts_with(|first: char| first.is_ascii_lowercase())
            && line.contains('.')
            && !line.contains([' ', '/']);
        if is_command {
            run_named(view, line);
        } else {
            self.run_command_line(view, line);
        }
    }

    pub(super) fn feed_named_command(&mut self, view: &mut View<'_>, key: char) -> bool {
        if matches!(key, COMMAND | OPERATOR) && self.named_command.is_none() {
            self.named_command = Some((key, String::new()));
            return true;
        }
        let Some((kind, mut name)) = self.named_command.take() else {
            return false;
        };
        match key {
            ENTER if kind == OPERATOR => self.wait_for_operator(view, &name),
            ENTER => {
                self.run_line(view, &name);
                if self.mode == Mode::Normal || self.mode.is_visual() {
                    self.follow_selection(view);
                }
            }
            ESCAPE => {}
            _ => {
                name.push(key);
                self.named_command = Some((kind, name));
            }
        }
        true
    }
}
