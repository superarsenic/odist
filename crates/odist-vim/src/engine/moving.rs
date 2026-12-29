use super::Engine;
use crate::Direction;
use crate::command::{Find, Motion, is_mark_name};
use crate::host::Passage;
use crate::motions::{Mover, Purpose, Reach, Target};
use crate::places::Places;
use crate::view::View;
use odist_core::Position;

const LAST_JUMP_MARKS: [char; 2] = ['\'', '`'];

impl Engine {
    pub(super) fn target(
        &mut self,
        view: &mut View<'_>,
        from: Position,
        motion: Motion,
        count: Option<u32>,
    ) -> Option<Target> {
        self.target_for(view, from, motion, count, false)
    }

    pub(super) fn operator_target(
        &mut self,
        view: &mut View<'_>,
        from: Position,
        motion: Motion,
        count: Option<u32>,
    ) -> Option<Target> {
        self.target_for(view, from, motion, count, true)
    }

    fn target_for(
        &mut self,
        view: &mut View<'_>,
        from: Position,
        motion: Motion,
        count: Option<u32>,
        for_operator: bool,
    ) -> Option<Target> {
        if let Motion::Mark { name, whole_line } = motion {
            return self.marked(view, name, whole_line);
        }
        let purpose = Purpose {
            for_operator,
            may_stand_after_text: self.may_stand_after_text(),
        };
        if let Motion::Find(find) = motion {
            self.last_find = Some(find);
        }
        let mover = Mover {
            view,
            from,
            count,
            purpose,
        };
        if let Motion::RepeatFind { reversed } = motion {
            let last = self.last_find?;
            let direction = if reversed {
                last.direction.reversed()
            } else {
                last.direction
            };
            return mover.repeated_find(Find { direction, ..last });
        }
        mover.target(motion)
    }

    pub(super) fn set_mark(&mut self, name: char, position: Position) {
        if is_mark_name(name) {
            self.places().set_mark(name, position);
        }
    }

    pub(super) fn leave_for_jump(&mut self, view: &mut View<'_>, from: Position) {
        view.host.leave_place(from);
        self.places()
            .leave(from, &mut |one, other| view.is_on_same_line(one, other));
    }

    pub(super) fn step_through_jumps(
        &mut self,
        view: &mut View<'_>,
        direction: Direction,
        count: u32,
    ) {
        let target = match view.host.step_through_places(direction, count) {
            Passage::NotKept => self.kept_jump(view, direction, count),
            Passage::Here(place) => Some(place),
            Passage::Nowhere | Passage::Elsewhere => None,
        };
        if let Some(target) = target {
            let position = self.clamped(view, target);
            view.place_cursor(position);
        }
    }

    fn kept_jump(
        &mut self,
        view: &mut View<'_>,
        direction: Direction,
        count: u32,
    ) -> Option<Position> {
        let page = view.page.clone();
        let exists = |place: Position| page.holds(place.node);
        match direction {
            Direction::Forward => self.places().newer(count, exists),
            Direction::Backward => {
                let from = view.cursor();
                let mut same_line = |one, other| view.is_on_same_line(one, other);
                self.places().older(from, count, &mut same_line, exists)
            }
        }
    }

    fn marked(&mut self, view: &mut View<'_>, name: char, whole_line: bool) -> Option<Target> {
        let place = if LAST_JUMP_MARKS.contains(&name) {
            self.places().before_last_jump()
        } else {
            self.places().mark(name)
        };
        let Some(place) = place.filter(|place| view.page.holds(place.node)) else {
            view.host.show_message("Mark not set");
            return None;
        };
        let position = self.clamped(view, place);
        if !whole_line {
            return Some(Target::new(position, Reach::Exclusive));
        }
        let line = view.line_at(position);
        Some(Target::new(view.first_text_of(line), Reach::Lines))
    }

    pub(super) fn places(&mut self) -> &mut Places {
        self.places.entry(self.document).or_default()
    }
}
