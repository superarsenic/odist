use super::Engine;
use crate::command::{
    Action, Motion, Object, Operator, REGISTER_PREFIX, SELECT_CELLS, Unfinished, Verb,
    is_control_motion, is_register_name, parse_visual,
};
use crate::keys::{ESCAPE, OPERATOR};
use crate::mode::Mode;
use crate::objects::object_range;
use crate::tables::extent_of_object;
use crate::view::View;
use odist_core::{Position, Selection, StyleRef, TableExtent};

const SELECTION_RANGE: &str = "'<,'>";

impl Engine {
    pub(super) fn feed_visual(&mut self, view: &mut View<'_>, key: char) -> bool {
        let starts_command = self.pending.is_empty() && !self.is_in_leader;
        if starts_command && key == REGISTER_PREFIX && self.leader.key != Some(key) {
            self.pending.push(key);
            return true;
        }
        if self.pending == [REGISTER_PREFIX] && !self.is_in_leader {
            self.pending.clear();
            self.register = Some(key).filter(|name| is_register_name(*name));
            return true;
        }
        let consumed = self.feed_visual_command(view, key);
        if self.pending.is_empty() {
            self.register = None;
        }
        consumed
    }

    pub(super) fn show_visual(&mut self, view: &mut View<'_>, visual: Selection) {
        self.visual = Some(visual);
        let mode = self.mode;
        self.places().show(mode, visual);
        let Selection { anchor, caret } = visual;
        let document = view.page.document();
        let is_backward = view.page.is_before(caret, anchor);
        let shown = if let Some(extent) = self.extent_of_visual(view, visual) {
            document.extend_in_table(visual, extent)
        } else if self.mode == Mode::VisualCells {
            if document.selected_cells(visual).is_empty() {
                document.extend_in_table(visual, TableExtent::Cell)
            } else {
                visual
            }
        } else if self.mode == Mode::VisualLine {
            let (first, last) = (view.line_at(anchor), view.line_at(caret));
            if is_backward && first != last {
                Selection {
                    anchor: view.text_end_of(first),
                    caret: view.start_of(last),
                }
            } else {
                Selection {
                    anchor: view.start_of(first),
                    caret: view.text_end_of(last),
                }
            }
        } else if is_backward {
            Selection {
                anchor: view.after(anchor),
                caret,
            }
        } else {
            Selection {
                anchor,
                caret: view.after(caret),
            }
        };
        view.host.set_selection(shown);
        self.shown_selection = Some(view.host.selection());
    }

    fn feed_visual_command(&mut self, view: &mut View<'_>, key: char) -> bool {
        if self.feed_shared(view, key) {
            return true;
        }
        let visual = self.visual_selection(view);
        if self.pending.is_empty() {
            match key {
                ESCAPE => self.leave_visual(view, visual.caret),
                'v' => self.switch_visual(view, Mode::Visual, visual),
                SELECT_CELLS if Self::may_select_cells(view, visual) => {
                    self.switch_visual(view, Mode::VisualCells, visual);
                }
                SELECT_CELLS => self.switch_visual(view, Mode::Visual, visual),
                'V' => self.switch_visual(view, Mode::VisualLine, visual),
                ':' => self.open_command_line(view, visual),
                'o' => self.show_visual(
                    view,
                    Selection {
                        anchor: visual.caret,
                        caret: visual.anchor,
                    },
                ),
                'p' | 'P' => self.put_over_selection(view),
                _ if key < ' ' && key != OPERATOR && !is_control_motion(key) => return false,
                _ => match operator_on_selection(key) {
                    Some(operator) => self.operate_on_selection(view, operator, visual),
                    None => self.continue_visual_command(view, key, visual),
                },
            }
        } else {
            self.continue_visual_command(view, key, visual);
        }
        true
    }

    fn continue_visual_command(&mut self, view: &mut View<'_>, key: char, visual: Selection) {
        self.pending.push(key);
        let parsed = parse_visual(&self.pending);
        if parsed == Err(Unfinished::NeedsMoreKeys) {
            return;
        }
        self.pending.clear();
        let Ok(command) = parsed else {
            self.fail();
            return;
        };
        match command.verb {
            Verb::Select(object) => {
                self.select_object(view, object, command.count.unwrap_or(1), visual);
            }
            Verb::Act(Action::SetMark(name)) => self.set_mark(name, visual.caret),
            Verb::Act(Action::RecordMacro(name)) => self.record_macro(name),
            Verb::Act(Action::PlayMacro(name)) => {
                self.play_macro(view, name, command.count.unwrap_or(1));
            }
            Verb::Move(motion) => self.move_visual(view, motion, command.count, visual),
            Verb::OperateOnSelection(operator) => {
                self.operate_on_selection(view, operator, visual);
            }
            Verb::Act(_)
            | Verb::Operate(..)
            | Verb::RemoveSurrounding(_)
            | Verb::ChangeSurrounding(..) => {}
        }
    }

    fn move_visual(
        &mut self,
        view: &mut View<'_>,
        motion: Motion,
        count: Option<u32>,
        visual: Selection,
    ) {
        let Selection { anchor, caret } = visual;
        if self.mode == Mode::VisualCells {
            let caret = self
                .cell_target(view, caret, motion, count)
                .unwrap_or(caret);
            self.show_visual(view, Selection { anchor, caret });
            return;
        }
        let Some(target) = self.target(view, caret, motion, count) else {
            self.fail();
            return;
        };
        if motion.is_jump() {
            self.leave_for_jump(view, caret);
        }
        let caret = view.on_character(target.position);
        self.show_visual(view, Selection { anchor, caret });
    }

    fn select_object(
        &mut self,
        view: &mut View<'_>,
        object: Object,
        count: u32,
        visual: Selection,
    ) {
        if let Some(extent) = extent_of_object(object.kind) {
            self.select_extent(view, extent, object.around, count, visual.caret);
            return;
        }
        let levels = |style: StyleRef| view.host.heading_level(style);
        let Some(range) = object_range(&view.page, visual.caret, object, count, &levels) else {
            return;
        };
        self.visual_extent = None;
        if self.mode == Mode::VisualCells {
            self.mode = Mode::Visual;
        }
        let caret = if range.linewise {
            self.mode = Mode::VisualLine;
            let last = view.page.index_of(range.end.node);
            Position::new(range.end.node, view.last_character_of(last))
        } else if range.start == range.end {
            return;
        } else {
            view.before(range.end)
        };
        let anchor = range.start;
        self.show_visual(view, Selection { anchor, caret });
    }

    fn switch_visual(&mut self, view: &mut View<'_>, mode: Mode, visual: Selection) {
        self.visual_extent = None;
        if self.mode == mode {
            self.leave_visual(view, visual.caret);
        } else if self.mode == Mode::VisualCells && mode == Mode::Visual {
            self.mode = mode;
            let caret = view.on_character(visual.caret);
            self.show_visual(view, Selection::at(caret));
        } else {
            self.mode = mode;
            self.show_visual(view, visual);
        }
    }

    fn leave_visual(&mut self, view: &mut View<'_>, caret: Position) {
        self.enter(Mode::Normal);
        view.place_cursor(caret);
        self.clamp(view);
    }

    fn open_command_line(&mut self, view: &View<'_>, visual: Selection) {
        let (anchor, caret) = view.page.in_order(visual.anchor, visual.caret);
        self.places().select(Selection { anchor, caret });
        self.enter(Mode::CommandLine);
        self.command_line = SELECTION_RANGE.to_owned();
    }

    fn visual_selection(&self, view: &View<'_>) -> Selection {
        self.visual.unwrap_or_else(|| view.host.selection())
    }
}

fn operator_on_selection(key: char) -> Option<Operator> {
    match key {
        'x' => Some(Operator::Delete),
        's' => Some(Operator::Change),
        _ => Operator::from_key(key).or_else(|| Operator::from_key_after_g(key)),
    }
}
