use super::{EditorView, Notice};
use gpui::{Context, CursorStyle, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Window};
use scribe_core::{Document, Selection, Transaction, edit};
use scribe_layout::{GrabbedBorder, PulledSize, TableBorder};

pub struct BorderPull {
    border: TableBorder,
    grabbed: GrabbedBorder,
    pressed: gpui::Point<Pixels>,
    pulled_to: Option<PulledSize>,
}

pub const fn cursor_over(border: TableBorder) -> CursorStyle {
    match border {
        TableBorder::AfterColumn { .. } => CursorStyle::ResizeColumn,
        TableBorder::BelowRow { .. } => CursorStyle::ResizeRow,
    }
}

fn resize(document: &Document, selection: Selection, size: &PulledSize) -> Transaction {
    match size {
        PulledSize::Columns { table, shares } => {
            edit::set_column_shares(document, selection, *table, shares)
        }
        PulledSize::Row { row, points } => {
            edit::set_row_heights(document, selection, &[*row], *points)
        }
    }
}

impl EditorView {
    pub fn border_at_hand(&self) -> Option<TableBorder> {
        let pulled = self.border_pull.as_ref().map(|pull| pull.border);
        pulled.or(self.border_below_mouse)
    }

    pub(super) fn grab_border(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let place = self.on_page(event.position);
        if self.page.layout().table_border_at(place).is_none() {
            return false;
        }
        self.accept_composition(window, cx);
        let layout = self.page.layout();
        let place = self.on_page(event.position);
        let grabbed = layout
            .table_border_at(place)
            .and_then(|border| Some((border, layout.grab_border(border, place)?)));
        self.border_pull = grabbed.map(|(border, grabbed)| BorderPull {
            border,
            grabbed,
            pressed: event.position,
            pulled_to: None,
        });
        cx.notify();
        self.border_pull.is_some()
    }

    pub(super) fn pull_border(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            self.drop_border(cx);
            return;
        }
        let place = self.on_page(event.position);
        let Some(pull) = &mut self.border_pull else {
            return;
        };
        if event.position == pull.pressed {
            pull.pulled_to = None;
            self.page.end_preview();
        } else {
            let size = self.page.layout().pull_border(&pull.grabbed, place);
            let shown = self
                .page
                .preview(|document, selection| resize(document, selection, &size));
            if let Err(refusal) = shown {
                cx.emit(Notice::from(&refusal));
            }
            pull.pulled_to = Some(size);
        }
        cx.notify();
    }

    pub(super) fn let_go_of_border(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pull) = self.border_pull.take() else {
            return;
        };
        cx.notify();
        self.page.end_preview();
        if let Some(size) = pull.pulled_to {
            self.change(window, cx, |page| {
                let edit = resize(page.document(), page.selection(), &size);
                page.commit_in_place(edit)
            });
        }
    }

    pub(super) fn drop_border(&mut self, cx: &mut Context<Self>) {
        if self.border_pull.take().is_some() {
            self.page.end_preview();
            cx.notify();
        }
    }

    pub(super) fn see_border_below(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let is_free = event.pressed_button.is_none() && self.is_over_text(event.position);
        let border = if is_free {
            let place = self.on_page(event.position);
            self.page.layout().table_border_at(place)
        } else {
            None
        };
        if border != self.border_below_mouse {
            self.border_below_mouse = border;
            cx.notify();
        }
    }
}
