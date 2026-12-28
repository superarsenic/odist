use super::Engine;
use crate::command::{Awaited, awaited};
use crate::host::Host;
use crate::mappings::{Found, MappedMode, Mapping, Mappings};
use crate::mode::Mode;
use crate::view::View;
use odist_commands::LeaderStep;
use std::sync::Arc;

const MOST_IN_A_ROW: usize = 200;
const ENDLESS: &str = "The mapping starts itself again and again";

impl Engine {
    pub fn set_mappings(&mut self, mappings: Arc<Mappings>) {
        self.mappings = mappings;
    }

    pub fn is_waiting_for_time(&self) -> bool {
        !self.typed_ahead.is_empty() || (self.is_in_leader && self.may_end_leader())
    }

    pub fn time_is_up(&mut self, host: &mut dyn Host) {
        let Some(mut view) = View::of(host) else {
            return;
        };
        self.begin_keys();
        if self.is_in_leader && self.may_end_leader() {
            self.end_leader(&mut view);
            self.play_waiting(&mut view);
        } else {
            self.take_typed(&mut view, true);
        }
    }

    pub fn waiting_keys(&self) -> Vec<char> {
        [self.pending.as_slice(), &self.typed_ahead].concat()
    }

    pub(super) fn take_typed(&mut self, view: &mut View<'_>, is_time_up: bool) -> bool {
        let mut is_used = true;
        while let Some(first) = self.typed_ahead.first().copied() {
            match self.mapping_for(view, &self.typed_ahead, is_time_up) {
                Found::Waiting => return true,
                Found::Plays(length, mapping) => {
                    let keys: Vec<char> = self.typed_ahead.drain(..length).collect();
                    self.start_mapping(view, &keys, &mapping);
                    is_used = true;
                }
                Found::Nothing => {
                    self.typed_ahead.remove(0);
                    is_used = self.feed_unmapped(view, first);
                    let is_late = is_time_up || !self.typed_ahead.is_empty();
                    if !is_used && is_late && self.mode.is_typing() {
                        self.type_again(view, first);
                        is_used = true;
                    }
                }
            }
            self.play_waiting(view);
        }
        is_used
    }

    pub(super) fn play_mapped(&mut self, view: &mut View<'_>, first: char) {
        let mut keys = vec![first];
        let found = loop {
            match self.mapping_for(view, &keys, false) {
                Found::Waiting => match self.next_mapped_key() {
                    Some(key) => keys.push(key),
                    None => break self.mapping_for(view, &keys, true),
                },
                found => break found,
            }
        };
        match found {
            Found::Plays(length, mapping) => {
                let rest = keys.split_off(length);
                self.play_keys(view, rest, 1, true);
                self.start_mapping(view, &keys, &mapping);
            }
            Found::Waiting | Found::Nothing => {
                let rest = keys.split_off(1);
                self.play_keys(view, rest, 1, true);
                self.play_unmapped(view, first);
            }
        }
    }

    pub(super) fn feed_unmapped(&mut self, view: &mut View<'_>, key: char) -> bool {
        self.mapped_in_a_row = 0;
        self.keeps_selection = false;
        self.feed_step(view, key)
    }

    pub(super) fn start_mapping(&mut self, view: &mut View<'_>, keys: &[char], mapping: &Mapping) {
        self.mapped_in_a_row += 1;
        if self.mapped_in_a_row > MOST_IN_A_ROW {
            view.host.show_message(ENDLESS);
            self.mapped_in_a_row = 0;
            self.fail();
            return;
        }
        let plays = mapping.plays.to_vec();
        if mapping.is_remapped && plays.starts_with(keys) {
            let (own, rest) = plays.split_at(keys.len());
            self.play_keys(view, rest.to_vec(), 1, true);
            self.play_keys(view, own.to_vec(), 1, false);
        } else {
            self.play_keys(view, plays, 1, mapping.is_remapped);
        }
    }

    pub(super) fn mode_of_leader(&self, host: &dyn Host) -> MappedMode {
        if self.mode.is_visual() || !host.selection().is_empty() {
            MappedMode::Visual
        } else {
            MappedMode::Normal
        }
    }

    fn may_end_leader(&self) -> bool {
        let modes = [MappedMode::Normal, MappedMode::Visual];
        let is_mapped = modes
            .into_iter()
            .any(|mode| self.mappings.exactly(mode, &self.pending).is_some());
        let step = self.leader.step(&self.leader_sequence());
        is_mapped || matches!(step, LeaderStep::Run(_))
    }

    fn mapping_for(&self, view: &View<'_>, keys: &[char], is_time_up: bool) -> Found {
        match self.mapped_mode(view, keys) {
            Some(mode) => self.mappings.find(mode, keys, is_time_up),
            None => Found::Nothing,
        }
    }

    fn mapped_mode(&self, view: &View<'_>, keys: &[char]) -> Option<MappedMode> {
        if self.is_in_leader || self.named_command.is_some() || self.typed_search.is_some() {
            return None;
        }
        let first = keys.first().copied();
        let starts_leader = self.pending.is_empty() && first == self.leader.key;
        let continues_count =
            first == Some('0') && self.pending.last().is_some_and(char::is_ascii_digit);
        match self.mode {
            Mode::CommandLine => None,
            Mode::Insert | Mode::Replace => Some(MappedMode::Insert),
            _ if starts_leader || continues_count => None,
            Mode::Visual | Mode::VisualLine | Mode::VisualCells => {
                (awaited(&self.pending) == Awaited::Command).then_some(MappedMode::Visual)
            }
            Mode::Normal => match awaited(&self.pending) {
                Awaited::Command if self.pending.is_empty() => Some(self.mode_of_leader(view.host)),
                Awaited::Command => Some(MappedMode::Normal),
                Awaited::Motion => Some(MappedMode::Pending),
                Awaited::Other => None,
            },
        }
    }
}
