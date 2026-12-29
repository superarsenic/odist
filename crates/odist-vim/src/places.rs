use crate::mode::Mode;
use crate::place::Place;
use odist_core::{Position, Selection, Transaction};
use std::collections::HashMap;

pub const MOST_JUMPS: usize = 100;

pub type SameLine<'s> = &'s mut dyn FnMut(Position, Position) -> bool;

#[derive(Clone, Debug, Default)]
pub struct Places {
    marks: HashMap<char, Place>,
    jumps: Vec<Place>,
    current: usize,
    left: Option<Place>,
    selected: Option<[Place; 2]>,
    shown: Option<(Mode, [Place; 2])>,
}

impl Places {
    pub fn set_mark(&mut self, name: char, position: Position) {
        self.marks.insert(name, Place::at(position));
    }

    pub fn mark(&self, name: char) -> Option<Position> {
        self.marks.get(&name).map(Place::position)
    }

    pub fn before_last_jump(&self) -> Option<Position> {
        self.left.as_ref().map(Place::position)
    }

    pub fn select(&mut self, selection: Selection) {
        self.selected = Some([selection.anchor, selection.caret].map(Place::at));
    }

    pub fn last_selection(&self) -> Option<Selection> {
        let [anchor, caret] = self.selected.as_ref()?;
        Some(Selection {
            anchor: anchor.position(),
            caret: caret.position(),
        })
    }

    pub fn show(&mut self, mode: Mode, selection: Selection) {
        let places = [selection.anchor, selection.caret].map(Place::at);
        self.shown = Some((mode, places));
    }

    pub fn last_shown(&self) -> Option<(Mode, Selection)> {
        let (mode, [anchor, caret]) = self.shown.as_ref()?;
        let (anchor, caret) = (anchor.position(), caret.position());
        Some((*mode, Selection { anchor, caret }))
    }

    pub fn follow(&mut self, transaction: &Transaction) {
        let marks = self.marks.values_mut();
        let places = marks
            .chain(&mut self.jumps)
            .chain(&mut self.left)
            .chain(self.selected.iter_mut().flatten())
            .chain(self.shown.iter_mut().flat_map(|(_, places)| places));
        for place in places {
            place.follow(transaction);
        }
    }

    pub fn leave(&mut self, from: Position, same_line: SameLine<'_>) {
        self.add(from, same_line);
        self.left = Some(Place::at(from));
    }

    pub fn older(
        &mut self,
        from: Position,
        count: u32,
        same_line: SameLine<'_>,
        exists: impl Fn(Position) -> bool,
    ) -> Option<Position> {
        if self.current == self.jumps.len() {
            self.add(from, same_line);
            self.current -= 1;
        }
        let present = |index: &usize| exists(self.jumps[*index].position());
        let target = (0..self.current)
            .rev()
            .filter(present)
            .take(count as usize)
            .last();
        self.go_to(target)
    }

    pub fn newer(&mut self, count: u32, exists: impl Fn(Position) -> bool) -> Option<Position> {
        let present = |index: &usize| exists(self.jumps[*index].position());
        let target = (self.current + 1..self.jumps.len())
            .filter(present)
            .take(count as usize)
            .last();
        self.go_to(target)
    }

    fn go_to(&mut self, target: Option<usize>) -> Option<Position> {
        self.current = target?;
        self.jumps.get(self.current).map(Place::position)
    }

    fn add(&mut self, position: Position, same_line: SameLine<'_>) {
        self.jumps
            .retain(|jump| !same_line(jump.position(), position));
        self.jumps.push(Place::at(position));
        if self.jumps.len() > MOST_JUMPS {
            self.jumps.remove(0);
        }
        self.current = self.jumps.len();
    }
}

#[cfg(test)]
mod tests {
    use super::{MOST_JUMPS, Places};
    use odist_core::{Id, Position};

    #[test]
    fn only_the_newest_jumps_are_kept() {
        let node = Id::generate();
        let at = |offset: usize| Position::new(node, u32::try_from(offset).unwrap());
        let mut places = Places::default();
        for offset in 0..MOST_JUMPS + 20 {
            places.leave(at(offset), &mut |one, other| one == other);
        }
        let here = at(MOST_JUMPS + 20);
        let oldest = places.older(here, 1000, &mut |one, other| one == other, |_| true);
        assert_eq!(oldest, Some(at(21)));
        assert_eq!(places.newer(1000, |_| true), Some(here));
    }

    #[test]
    fn places_that_are_gone_are_passed_over() {
        let (kept, gone) = (Id::generate(), Id::generate());
        let mut places = Places::default();
        for node in [kept, gone] {
            places.leave(Position::new(node, 0), &mut |one, other| one == other);
        }
        let older = places.older(
            Position::new(kept, 5),
            1,
            &mut |one, other| one == other,
            |place| place.node == kept,
        );
        assert_eq!(older, Some(Position::new(kept, 0)));
    }
}
