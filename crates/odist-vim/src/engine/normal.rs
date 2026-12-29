use super::Engine;
use crate::Direction;
use crate::command::{
    Action, Command, Extent, Motion, Operator, Unfinished, Verb, is_control_action,
    is_control_motion, parse_normal,
};
use crate::keys::{ESCAPE, OPERATOR};
use crate::mode::Mode;
use crate::motions::{Reach, Target};
use crate::view::View;
use odist_core::{Position, Selection};

const SUGGEST: &str = "editor.spelling.suggest";
const LEARN: &str = "editor.spelling.addToPersonal";

impl Engine {
    pub(super) fn feed_normal(&mut self, view: &mut View<'_>, key: char) -> bool {
        if self.feed_shared(view, key) {
            return true;
        }
        if self.pending.is_empty() {
            if key == ESCAPE {
                return true;
            }
            let is_command = key == OPERATOR || is_control_action(key) || is_control_motion(key);
            if key < ' ' && !is_command {
                return false;
            }
        }
        self.pending.push(key);
        let parsed = parse_normal(&self.pending);
        if parsed == Err(Unfinished::NeedsMoreKeys) {
            return true;
        }
        self.pending.clear();
        if parsed.is_err() {
            self.fail();
        }
        if let Ok(command) = parsed {
            self.register = command.register;
            self.execute(view, command);
            self.register = None;
            self.remember_change(command);
        }
        true
    }

    pub(super) fn execute(&mut self, view: &mut View<'_>, command: Command) {
        match command.verb {
            Verb::Move(motion) => self.move_cursor(view, motion, command.count),
            Verb::Act(Action::Repeat) => self.repeat_last_change(view, command.count),
            Verb::Act(Action::DeleteToLineEnd) => {
                let end = Extent::Motion(Motion::LineEnd);
                self.operate(view, Operator::Delete, end, command.count);
            }
            Verb::Act(Action::ChangeToLineEnd) => {
                let end = Extent::Motion(Motion::LineEnd);
                self.operate(view, Operator::Change, end, command.count);
            }
            Verb::Act(action) => self.act(view, action, command.count.unwrap_or(1)),
            Verb::Operate(operator, extent) => {
                self.operate(view, operator, extent, command.count);
            }
            Verb::RemoveSurrounding(sign) => {
                self.remove_surrounding(view, sign, command.count.unwrap_or(1));
            }
            Verb::ChangeSurrounding(old, new) => {
                self.change_surrounding(view, old, new, command.count.unwrap_or(1));
            }
            Verb::OperateOnSelection(_) | Verb::Select(_) => {}
        }
    }

    fn move_cursor(&mut self, view: &mut View<'_>, motion: Motion, count: Option<u32>) {
        let from = view.cursor();
        let Some(target) = self.target(view, from, motion, count) else {
            self.fail();
            return;
        };
        view.place_cursor(target.position);
        self.clamp(view);
        if self.is_stuck(view, motion, from) {
            self.fail();
        }
        if motion.is_jump() {
            self.leave_for_jump(view, from);
        }
    }

    fn act(&mut self, view: &mut View<'_>, action: Action, count: u32) {
        let from = view.cursor();
        match action {
            Action::Insert => self.enter_insert(view, from),
            Action::Append => {
                let position = view.after(from);
                self.enter_insert(view, position);
            }
            Action::InsertAtLineText => {
                let line = view.line_at(from);
                let position = view.first_text_of(line);
                self.enter_insert(view, position);
            }
            Action::AppendAtLineEnd => {
                let line = view.line_at(from);
                let position = view.text_end_of(line);
                self.enter_insert(view, position);
            }
            Action::Undo | Action::Redo => {
                for _ in 0..count {
                    let step = if action == Action::Undo {
                        view.host.undo()
                    } else {
                        view.host.redo()
                    };
                    let Some(transaction) = step else {
                        break;
                    };
                    self.follow_edit(&transaction);
                }
                view.reload();
                self.clamp(view);
            }
            Action::Visual => self.start_visual(view, Mode::Visual),
            Action::VisualCells if Self::may_select_cells(view, Selection::at(from)) => {
                self.start_visual(view, Mode::VisualCells);
            }
            Action::VisualCells => self.start_visual(view, Mode::Visual),
            Action::VisualLine => self.start_visual(view, Mode::VisualLine),
            Action::CommandLine => {
                self.command_line.clear();
                self.enter(Mode::CommandLine);
            }
            Action::Search(direction) => {
                self.leave_for_jump(view, from);
                self.search_for(view, direction);
            }
            Action::SetMark(name) => self.set_mark(name, from),
            Action::Jump(direction) => self.step_through_jumps(view, direction, count),
            Action::RecordMacro(name) => self.record_macro(name),
            Action::PlayMacro(name) => self.play_macro(view, name, count),
            Action::CorrectWord | Action::LearnWord => {
                let command = if action == Action::CorrectWord {
                    SUGGEST
                } else {
                    LEARN
                };
                view.host.run_command(command);
                view.reload();
                view.place_cursor(view.host.selection().anchor);
                self.clamp(view);
            }
            Action::ScrollLineTo(place) => view.host.scroll_line_to(place),
            Action::OpenLink => {
                if !view.host.open_link() {
                    view.host.show_message("No link here");
                }
            }
            Action::SelectAgain => self.select_again(view),
            Action::OpenBelow => self.open_below(view),
            Action::OpenAbove => self.open_above(view),
            Action::DeleteCharacters(direction) => {
                let to = self.characters_away(view, from, direction, count);
                if to != from {
                    let target = Target::new(to, Reach::Exclusive);
                    self.apply_to_target(view, Operator::Delete, from, target);
                }
            }
            Action::ChangeCharacters => {
                let to = self.characters_away(view, from, Direction::Forward, count);
                self.apply_to_characters(view, Operator::Change, from, to);
            }
            Action::ChangeLines => self.operate_on_lines(view, Operator::Change, count),
            Action::YankLines => self.operate_on_lines(view, Operator::Yank, count),
            Action::Join => self.join(view, count),
            Action::SwitchCase => self.switch_case(view, count),
            Action::ReplaceCharacters(replacement) => {
                self.replace_characters(view, replacement, count);
            }
            Action::Replace => self.enter(Mode::Replace),
            Action::Put(direction) => self.put(view, direction, count),
            Action::DeleteToLineEnd | Action::ChangeToLineEnd | Action::Repeat => {}
        }
    }

    fn is_stuck(&self, view: &mut View<'_>, motion: Motion, from: Position) -> bool {
        let to = view.cursor();
        match motion {
            Motion::Vertical(..) | Motion::HalfPage(_) | Motion::NextLine => {
                view.is_on_same_line(from, to)
            }
            Motion::Character(_)
            | Motion::WordStart(..)
            | Motion::WordEnd(..)
            | Motion::Sentence(_)
            | Motion::Paragraph(_)
            | Motion::Column(_) => from == to,
            _ => false,
        }
    }

    fn characters_away(
        &mut self,
        view: &mut View<'_>,
        from: Position,
        direction: Direction,
        count: u32,
    ) -> Position {
        self.operator_target(view, from, Motion::Character(direction), Some(count))
            .map_or(from, |target| target.position)
    }

    fn select_again(&mut self, view: &mut View<'_>) {
        let Some((mode, selection)) = self.places().last_shown() else {
            self.fail();
            return;
        };
        let [anchor, caret] = [selection.anchor, selection.caret];
        if !view.page.holds(anchor.node) || !view.page.holds(caret.node) {
            self.fail();
            return;
        }
        let [anchor, caret] = [anchor, caret].map(|place| self.clamped(view, place));
        self.enter(mode);
        self.show_visual(view, Selection { anchor, caret });
    }

    fn start_visual(&mut self, view: &mut View<'_>, mode: Mode) {
        let from = view.cursor();
        self.enter(mode);
        self.show_visual(view, Selection::at(from));
    }
}
