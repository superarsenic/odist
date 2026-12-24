use super::Engine;
use crate::command::{
    Action, Command, Motion, Unfinished, Verb, is_control_action, is_control_motion, parse_normal,
};
use crate::keys::ESCAPE;
use crate::mode::Mode;
use crate::view::View;
use scribe_core::Selection;

impl Engine {
    pub(super) fn feed_normal(&mut self, view: &mut View<'_>, key: char) -> bool {
        if self.feed_shared(view, key) {
            return true;
        }
        if self.pending.is_empty() {
            if key == ESCAPE {
                return true;
            }
            if key < ' ' && !is_control_action(key) && !is_control_motion(key) {
                return false;
            }
        }
        self.pending.push(key);
        let parsed = parse_normal(&self.pending);
        if parsed == Err(Unfinished::NeedsMoreKeys) {
            return true;
        }
        self.pending.clear();
        if let Ok(command) = parsed {
            self.register = command.register;
            self.execute(view, command);
            self.register = None;
        }
        true
    }

    fn execute(&mut self, view: &mut View<'_>, command: Command) {
        match command.verb {
            Verb::Move(motion) => self.move_cursor(view, motion, command.count),
            Verb::Act(action) => self.act(view, action, command.count.unwrap_or(1)),
            Verb::Operate(..) | Verb::OperateOnSelection(_) | Verb::Select(_) => {
                self.explain_missing_edit(view);
            }
        }
    }

    fn move_cursor(&mut self, view: &mut View<'_>, motion: Motion, count: Option<u32>) {
        let from = view.cursor();
        let Some(target) = self.target(view, from, motion, count) else {
            return;
        };
        view.place_cursor(target.position);
        self.clamp(view);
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
            Action::Visual | Action::VisualCells => self.start_visual(view, Mode::Visual),
            Action::VisualLine => self.start_visual(view, Mode::VisualLine),
            Action::CommandLine => {
                self.command_line.clear();
                self.enter(Mode::CommandLine);
            }
            Action::Search(direction) => {
                self.leave_for_jump(view, from);
                view.host.open_search(direction);
            }
            Action::SetMark(name) => self.set_mark(name, from),
            Action::Jump(direction) => self.step_through_jumps(view, direction, count),
            Action::OpenBelow
            | Action::OpenAbove
            | Action::DeleteCharacters(_)
            | Action::DeleteToLineEnd
            | Action::ChangeToLineEnd
            | Action::ChangeCharacters
            | Action::ChangeLines
            | Action::YankLines
            | Action::Join
            | Action::Put(_)
            | Action::SwitchCase
            | Action::Repeat
            | Action::ReplaceCharacters(_)
            | Action::Replace => self.explain_missing_edit(view),
        }
    }

    fn start_visual(&mut self, view: &mut View<'_>, mode: Mode) {
        let from = view.cursor();
        self.enter(mode);
        self.show_visual(view, Selection::at(from));
    }
}
