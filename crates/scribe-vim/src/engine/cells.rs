use super::Engine;
use crate::Direction;
use crate::command::{Motion, Operator};
use crate::mode::Mode;
use crate::registers::Shape;
use crate::tables::cell_away;
use crate::view::View;
use scribe_core::edit;
use scribe_core::{Position, Selection, TableExtent};

const TO_THE_EDGE: u32 = u32::MAX;

impl Engine {
    pub(super) fn may_select_cells(view: &View<'_>, visual: Selection) -> bool {
        let document = view.page.document();
        let table = |place: Position| document.table_at(place.node).map(|table| table.id());
        match (table(visual.anchor), table(visual.caret)) {
            (Some(one), Some(other)) => one == other || !document.selected_cells(visual).is_empty(),
            _ => false,
        }
    }

    pub(super) fn extent_of_visual(
        &self,
        view: &View<'_>,
        visual: Selection,
    ) -> Option<TableExtent> {
        let selects_rows = || {
            self.mode == Mode::VisualLine && !view.page.document().selected_cells(visual).is_empty()
        };
        self.visual_extent
            .or_else(|| selects_rows().then_some(TableExtent::Row))
    }

    pub(super) fn select_extent(
        &mut self,
        view: &mut View<'_>,
        extent: TableExtent,
        around: bool,
        count: u32,
        caret: Position,
    ) {
        let document = view.page.document();
        if document.table_at(caret.node).is_none() {
            return;
        }
        self.mode = Mode::Visual;
        self.visual_extent = around.then_some(extent);
        let last = further(view, caret, extent, count);
        let mut visual = Selection {
            anchor: caret,
            caret: last,
        };
        if !around {
            let cells = document.extend_in_table(visual, extent);
            visual = Selection {
                anchor: cells.anchor,
                caret: view.on_character(cells.caret),
            };
        }
        self.show_visual(view, visual);
    }

    pub(super) fn operate_on_extent(
        &mut self,
        view: &mut View<'_>,
        operator: Operator,
        extent: TableExtent,
        around: bool,
        count: u32,
    ) {
        let from = view.cursor();
        let chosen = Selection {
            anchor: from,
            caret: further(view, from, extent, count),
        };
        self.apply_to_cells(view, operator, chosen, extent, around);
    }

    pub(super) fn apply_to_cells(
        &mut self,
        view: &mut View<'_>,
        operator: Operator,
        chosen: Selection,
        extent: TableExtent,
        whole: bool,
    ) {
        let document = view.page.document();
        let (first, _) = view.page.in_order(chosen.anchor, chosen.caret);
        if document.table_at(first.node).is_none() {
            return;
        }
        let cells = document.extend_in_table(chosen, extent);
        let removes = whole && operator == Operator::Delete;
        if removes && extent != TableExtent::Table {
            self.explain_missing_edit(view);
            self.land(view, first);
            return;
        }
        let shape = if document.selected_cells(cells).is_empty() {
            Shape::Characters
        } else {
            Shape::Paragraphs
        };
        match operator {
            Operator::ClearFormatting => {
                self.clear_formatting(view, cells.anchor, cells.caret, true);
                self.land(view, first);
            }
            Operator::Yank => {
                self.keep(view, cells, shape, Some(extent), false);
                let landing = if extent == TableExtent::Cell {
                    cells.anchor
                } else {
                    first
                };
                self.land(view, landing);
            }
            Operator::Delete | Operator::Change => {
                self.keep(view, cells, shape, Some(extent), true);
                if removes {
                    self.remove_table(view, first);
                } else {
                    self.edit_range(view, operator, cells.anchor, cells.caret);
                }
            }
            _ => {
                self.edit_range(view, operator, cells.anchor, cells.caret);
                self.land(view, first);
            }
        }
    }

    pub(super) fn cell_target(
        &mut self,
        view: &mut View<'_>,
        caret: Position,
        motion: Motion,
        count: Option<u32>,
    ) -> Option<Position> {
        use Direction::{Backward, Forward};
        use TableExtent::{Column, Row};
        let times = count.unwrap_or(1).max(1);
        let away = |step, direction, count| cell_away(&view.page, caret, step, direction, count);
        match motion {
            Motion::Character(direction)
            | Motion::WordStart(direction, _)
            | Motion::WordEnd(direction, _)
            | Motion::Column(direction) => away(Column, direction, times),
            Motion::Vertical(direction, _) => away(Row, direction, times),
            Motion::LineStart | Motion::LineText | Motion::ParagraphStart => {
                away(Column, Backward, TO_THE_EDGE)
            }
            Motion::LineEnd | Motion::ParagraphEnd => away(Column, Forward, TO_THE_EDGE),
            Motion::FirstLine | Motion::LastLine => match count {
                Some(row) => {
                    let top = away(Row, Backward, TO_THE_EDGE).unwrap_or(caret);
                    let below = row.max(1) - 1;
                    Some(cell_away(&view.page, top, Row, Forward, below).unwrap_or(top))
                }
                None if motion == Motion::FirstLine => away(Row, Backward, TO_THE_EDGE),
                None => away(Row, Forward, TO_THE_EDGE),
            },
            _ => {
                let target = self.target(view, caret, motion, count)?.position;
                let table = |place: Position| {
                    let table = view.page.document().table_at(place.node)?;
                    Some(table.id())
                };
                (table(target)? == table(caret)?).then(|| view.on_character(target))
            }
        }
    }

    fn remove_table(&mut self, view: &mut View<'_>, inside: Position) {
        let document = view.page.document();
        let ends = document.table_at(inside.node).and_then(|table| {
            let first = document.first_block_within(table.id())?;
            Some((first.id, document.last_block_within(table.id())?.id))
        });
        if let Some((first, last)) = ends {
            let removal = edit::remove_blocks(document, Selection::at(inside), first, last);
            self.commit(view, removal);
            self.clamp(view);
        }
    }
}

fn further(view: &View<'_>, from: Position, extent: TableExtent, count: u32) -> Position {
    cell_away(
        &view.page,
        from,
        extent,
        Direction::Forward,
        count.max(1) - 1,
    )
    .unwrap_or(from)
}
