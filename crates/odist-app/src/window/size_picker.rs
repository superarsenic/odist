use crate::editor::TableSize;
use crate::theme::{Theme, font_size, small_font_size};
use crate::theme::{px, space};
use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement,
    KeyBinding, MouseMoveEvent, ParentElement, Pixels, Point, Render, Role,
    StatefulInteractiveElement, Styled, Window, actions, div,
};
use gpui_component::FocusTrapElement;

actions!(
    size_picker,
    [Wider, Narrower, Taller, Shorter, Accept, Dismiss]
);

const CONTEXT: &str = "OdistSizePicker";
const SHOWN_ROWS: usize = 8;
const SHOWN_COLUMNS: usize = 10;
const MOST_ROWS: usize = 100;
const MOST_COLUMNS: usize = 30;
const SQUARE: f32 = 20.0;
const BETWEEN_SQUARES: f32 = 3.0;
const TOP: f32 = 56.0;

pub fn bind_keys(cx: &mut App) {
    let context = Some(CONTEXT);
    cx.bind_keys([
        KeyBinding::new("right", Wider, context),
        KeyBinding::new("left", Narrower, context),
        KeyBinding::new("down", Taller, context),
        KeyBinding::new("up", Shorter, context),
        KeyBinding::new("enter", Accept, context),
        KeyBinding::new("escape", Dismiss, context),
    ]);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SizeFor {
    NewTable,
    DividedCell,
}

impl SizeFor {
    const fn at_first(self) -> TableSize {
        match self {
            Self::NewTable => TableSize::OF_A_NEW_TABLE,
            Self::DividedCell => TableSize {
                rows: 1,
                columns: 2,
            },
        }
    }

    const fn title(self) -> &'static str {
        match self {
            Self::NewTable => "Insert table",
            Self::DividedCell => "Split cell",
        }
    }

    const fn hint(self) -> &'static str {
        match self {
            Self::NewTable => "Arrow keys change the size, Enter inserts",
            Self::DividedCell => "Arrow keys change the size, Enter splits the cell",
        }
    }
}

pub enum SizeEvent {
    Chosen(SizeFor, TableSize),
    Dismissed,
}

pub struct SizePicker {
    purpose: SizeFor,
    size: TableSize,
    resting: Option<Point<Pixels>>,
    grid: FocusHandle,
    container: FocusHandle,
}

impl EventEmitter<SizeEvent> for SizePicker {}

impl SizePicker {
    pub fn new(purpose: SizeFor, cx: &mut Context<Self>) -> Self {
        Self {
            purpose,
            size: purpose.at_first(),
            resting: None,
            grid: cx.focus_handle(),
            container: cx.focus_handle(),
        }
    }

    fn resize(&mut self, change: impl FnOnce(&mut TableSize), cx: &mut Context<Self>) {
        change(&mut self.size);
        self.size.rows = self.size.rows.clamp(1, MOST_ROWS);
        self.size.columns = self.size.columns.clamp(1, MOST_COLUMNS);
        cx.notify();
    }

    fn follow(&mut self, point: Point<Pixels>, size: TableSize, cx: &mut Context<Self>) {
        let resting = *self.resting.get_or_insert(point);
        if resting != point && self.size != size {
            self.resize(|current| *current = size, cx);
        }
    }

    fn accept(&self, cx: &mut Context<Self>) {
        cx.emit(SizeEvent::Chosen(self.purpose, self.size));
    }

    fn square(&self, size: TableSize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = Theme::of(cx);
        let TableSize { rows, columns } = size;
        let is_included = rows <= self.size.rows && columns <= self.size.columns;
        let line = if is_included {
            theme.accent
        } else {
            theme.muted
        };
        let square = div()
            .id(("size", rows * SHOWN_COLUMNS + columns))
            .debug_selector(move || format!("size-{columns}x{rows}"))
            .size(px(SQUARE))
            .rounded(theme.small_radius)
            .border_1()
            .border_color(line)
            .on_mouse_move(cx.listener(move |picker, event: &MouseMoveEvent, _, cx| {
                picker.follow(event.position, size, cx);
            }))
            .on_click(cx.listener(move |picker, _, _, cx| {
                picker.size = size;
                picker.accept(cx);
            }));
        if is_included {
            square.bg(theme.accent_soft)
        } else {
            square
        }
    }
}

impl Focusable for SizePicker {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.grid.clone()
    }
}

impl Render for SizePicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let TableSize { rows, columns } = self.size;
        let mut lines = Vec::new();
        for rows in 1..=SHOWN_ROWS {
            let mut squares = Vec::new();
            for columns in 1..=SHOWN_COLUMNS {
                squares.push(self.square(TableSize { rows, columns }, cx));
            }
            let line = div().flex().gap(px(BETWEEN_SQUARES));
            lines.push(line.children(squares));
        }
        let grid = div()
            .id("size-grid")
            .debug_selector(|| "size-grid".into())
            .track_focus(&self.grid)
            .role(Role::SpinButton)
            .aria_label(format!("Table size: {columns} columns, {rows} rows"))
            .flex()
            .flex_col()
            .gap(px(BETWEEN_SQUARES))
            .children(lines);
        let panel = div()
            .id("size-picker")
            .debug_selector(|| "size-picker".into())
            .role(Role::Dialog)
            .aria_label(self.purpose.title())
            .key_context(CONTEXT)
            .on_action(cx.listener(|picker, _: &Wider, _, cx| {
                picker.resize(|size| size.columns += 1, cx);
            }))
            .on_action(cx.listener(|picker, _: &Narrower, _, cx| {
                picker.resize(|size| size.columns -= 1, cx);
            }))
            .on_action(cx.listener(|picker, _: &Taller, _, cx| {
                picker.resize(|size| size.rows += 1, cx);
            }))
            .on_action(cx.listener(|picker, _: &Shorter, _, cx| {
                picker.resize(|size| size.rows -= 1, cx);
            }))
            .on_action(cx.listener(|picker, _: &Accept, _, cx| picker.accept(cx)))
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(SizeEvent::Dismissed)))
            .on_mouse_down_out(cx.listener(|_, _, _, cx| cx.emit(SizeEvent::Dismissed)))
            .occlude()
            .p(space(12.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(space(8.0))
            .rounded(theme.popup_radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popup)
            .shadow_lg()
            .text_size(font_size())
            .text_color(theme.text)
            .child(format!("{columns} columns × {rows} rows"))
            .child(grid)
            .child(
                div()
                    .text_size(small_font_size())
                    .text_color(theme.muted)
                    .child(self.purpose.hint()),
            )
            .focus_trap("size-picker-focus", &self.container);
        div()
            .absolute()
            .top(px(TOP))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(panel)
    }
}
