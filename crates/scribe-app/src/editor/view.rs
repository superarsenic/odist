use super::commands::EditorCommand;
use super::layout_pool::LayoutPool;
use super::page::Page;
use super::reading::{OnScreen, Places, Reader, Reading};
use crate::commands::Run;
use crate::keys::CommandHost;
use crate::theme::Theme;
use gpui::accesskit::{ActionData, TextSelection};
use gpui::{
    AccessibleAction, App, Bounds, Context, CursorStyle, ElementInputHandler, Entity, FocusHandle,
    Focusable, Hsla, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, Pixels, Render, Rgba, Role, ScrollEvent,
    StatefulInteractiveElement, Styled, Subscription, Task, Window, canvas, div, point, px, size,
};
use scribe_commands::{Command, Focus};
use scribe_core::{ApplyError, Position, Selection};
use scribe_layout::{Caret, CaretShape, FrameRequest, Overlays, Palette};
use scribe_render::FramePainter;
use scribe_scene::{Color, Frame, Point, Rectangle};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

const WIDEST_COLUMN: f32 = 700.0;
const SIDE_MARGIN: f32 = 32.0;
const WHEEL_LINE: Pixels = px(24.0);
const FRAMES_WITHOUT_INPUT: u8 = 1;
const BLINK_TIME: Duration = Duration::from_millis(530);

struct Accepted {
    text: String,
    frames_left: u8,
}

pub struct EditorView {
    page: Page,
    painter: Rc<RefCell<FramePainter>>,
    focus: FocusHandle,
    bounds: Bounds<Pixels>,
    is_selecting: bool,
    accepted: Option<Accepted>,
    is_caret_shown: bool,
    blinking: Option<Task<()>>,
    reader: Reader,
    reading: Rc<RefCell<Option<(Reading, OnScreen)>>>,
    _focus_changes: [Subscription; 2],
}

impl EditorView {
    pub fn new(page: Page, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle().tab_stop(true);
        let focus_changes = [
            cx.on_focus(&focus, window, |view, _, cx| view.restart_blinking(cx)),
            cx.on_blur(&focus, window, |view, _, cx| {
                view.blinking = None;
                view.is_selecting = false;
                cx.notify();
            }),
        ];
        Self {
            page,
            painter: Rc::default(),
            focus,
            bounds: Bounds::default(),
            is_selecting: false,
            accepted: None,
            is_caret_shown: true,
            blinking: None,
            reader: Reader::new(Places::OF_THIS_SYSTEM),
            reading: Rc::default(),
            _focus_changes: focus_changes,
        }
    }

    pub fn page(&self) -> &Page {
        &self.page
    }

    pub(super) fn page_mut(&mut self) -> &mut Page {
        &mut self.page
    }

    pub(super) fn is_ending_input(&self) -> bool {
        self.accepted.is_some()
    }

    pub(super) fn was_accepted_already(&self, text: &str) -> bool {
        self.accepted
            .as_ref()
            .is_some_and(|accepted| accepted.text == text)
    }

    pub(super) fn change(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Page) -> Result<(), ApplyError>,
    ) {
        if let Err(error) = change(&mut self.page) {
            eprintln!("The text could not be changed: {error}");
        }
        window.invalidate_character_coordinates();
        self.restart_blinking(cx);
    }

    fn restart_blinking(&mut self, cx: &mut Context<Self>) {
        self.is_caret_shown = true;
        self.blinking = Some(cx.spawn(async move |view, cx| {
            loop {
                cx.background_executor().timer(BLINK_TIME).await;
                let blinked = view.update(cx, |view, cx| {
                    view.is_caret_shown = !view.is_caret_shown;
                    cx.notify();
                });
                if blinked.is_err() {
                    return;
                }
            }
        }));
        cx.notify();
    }

    fn accept_composition(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut accepted = None;
        self.change(window, cx, |page| {
            accepted = page.accept_composition()?;
            Ok(())
        });
        self.accepted = accepted.map(|text| Accepted {
            text,
            frames_left: FRAMES_WITHOUT_INPUT,
        });
    }

    fn count_frame_without_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(accepted) = &mut self.accepted else {
            return;
        };
        if accepted.frames_left == 0 {
            self.accepted = None;
            return;
        }
        accepted.frames_left -= 1;
        cx.on_next_frame(window, |_, _, cx| cx.notify());
    }

    fn origin(&self) -> Point {
        let width = f32::from(self.bounds.size.width);
        let margin = match self.page.paper() {
            Some(paper) => (width - paper.width) / 2.0 + paper.margin_left,
            None => (width - self.column_width()) / 2.0,
        };
        Point { x: margin, y: 0.0 }
    }

    fn column_width(&self) -> f32 {
        (f32::from(self.bounds.size.width) - 2.0 * SIDE_MARGIN).min(WIDEST_COLUMN)
    }

    pub(super) fn on_page(&self, place: gpui::Point<Pixels>) -> Point {
        let inside = place - self.bounds.origin;
        Point {
            x: f32::from(inside.x) - self.origin().x,
            y: f32::from(inside.y),
        }
    }

    pub(super) fn in_window(&self, area: Rectangle) -> Bounds<Pixels> {
        let corner = point(px(area.x + self.origin().x), px(area.y));
        Bounds::new(
            self.bounds.origin + corner,
            size(px(area.width), px(area.height)),
        )
    }

    pub(super) fn take_finished_layout(&mut self, cx: &mut Context<Self>) {
        if self.page.layout_mut().take_finished().changed {
            cx.notify();
        }
    }

    fn frame(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Frame {
        self.count_frame_without_input(window, cx);
        self.bounds = bounds;
        let height = f32::from(bounds.size.height);
        self.page.fit(self.column_width(), height);
        let pool = LayoutPool {
            background: cx.background_executor().clone(),
            app: cx.to_async(),
            view: cx.weak_entity(),
        };
        self.read_aloud(window, cx);
        let layout = self.page.layout_mut();
        layout.continue_in_background(&pool, &(Arc::new(|| ()) as _));
        let is_focused = self.focus.is_focused(window);
        let caret = (is_focused && self.is_caret_shown).then(|| Caret {
            position: self.page.selection().caret,
            shape: CaretShape::Bar,
        });
        self.page.layout().frame(&FrameRequest {
            origin: self.origin(),
            scale: window.scale_factor(),
            palette: &palette(&Theme::of(cx)),
            overlays: Overlays {
                selection: Some(self.page.selection()),
                caret,
                matches: None,
                table_guides: false,
            },
        })
    }

    fn read_aloud(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let reading = window
            .is_a11y_active()
            .then(|| self.reader.read(&mut self.page));
        for (node, position) in reading.iter().flat_map(Reading::starts) {
            let view = cx.weak_entity();
            window.on_a11y_action(node, AccessibleAction::ScrollIntoView, move |_, _, cx| {
                let _ = view.update(cx, |view, cx| view.scroll_to(position, cx));
            });
        }
        if reading.as_ref().is_some_and(Reading::is_unfinished) {
            cx.on_next_frame(window, |_, _, cx| cx.notify());
        }
        let on_screen = self.on_screen(window);
        self.reading
            .replace(reading.map(|reading| (reading, on_screen)));
    }

    fn on_screen(&self, window: &Window) -> OnScreen {
        let corner = self.in_window(Rectangle::new(0.0, 0.0, 0.0, 0.0)).origin;
        OnScreen {
            origin: Point {
                x: corner.x.into(),
                y: corner.y.into(),
            },
            scale: window.scale_factor(),
        }
    }

    fn scroll_to(&mut self, position: Position, cx: &mut Context<Self>) {
        self.page.layout_mut().reveal(position, 0.0, 0.0);
        cx.notify();
    }

    fn select_as_asked(
        &mut self,
        asked: &TextSelection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let selection = self.reading.borrow().as_ref().and_then(|(reading, _)| {
            Some(Selection {
                anchor: reading.position(&asked.anchor)?,
                caret: reading.position(&asked.focus)?,
            })
        });
        if let Some(selection) = selection.filter(|_| self.page.composed_text().is_none()) {
            self.change(window, cx, |page| {
                page.select(selection);
                Ok(())
            });
        }
    }

    pub(super) fn follow_screen_reader(
        &mut self,
        asked: &ActionData,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match asked {
            ActionData::SetTextSelection(selection) => self.select_as_asked(selection, window, cx),
            ActionData::Value(text) if self.page.composed_text().is_none() => {
                self.change(window, cx, |page| page.write(None, text));
            }
            _ => {}
        }
    }

    fn run(&mut self, action: &Run, window: &mut Window, cx: &mut Context<Self>) {
        match EditorCommand::called(&action.command) {
            Some(command) => self.change(window, cx, |page| page.run(command)),
            None => cx.propagate(),
        }
    }

    fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.accept_composition(window, cx);
        let place = self.on_page(event.position);
        let Some(hit) = self.page.layout_mut().hit_test(place) else {
            return;
        };
        self.is_selecting = event.click_count < 2;
        self.change(window, cx, |page| {
            match event.click_count {
                0 | 1 => page.put_caret(hit, event.modifiers.shift),
                2 => select_word(page, hit),
                _ => select_paragraph(page, hit),
            }
            Ok(())
        });
    }

    fn drag(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_selecting || event.pressed_button != Some(MouseButton::Left) {
            return;
        }
        let place = self.on_page(event.position);
        if let Some(hit) = self.page.layout_mut().hit_test(place) {
            self.change(window, cx, |page| {
                page.put_caret(hit, true);
                Ok(())
            });
        }
    }

    fn release(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.is_selecting = false;
    }

    fn scroll(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let distance = -f64::from(f32::from(event.delta.pixel_delta(WHEEL_LINE).y));
        self.page.layout_mut().scroll_by(distance);
        window.invalidate_character_coordinates();
        cx.notify();
    }
}

fn select_word(page: &mut Page, hit: Position) {
    let Some(paragraph) = page.layout_mut().paragraph(hit.node) else {
        return;
    };
    let layout = paragraph.layout();
    let start = layout.previous_word(layout.next_grapheme(hit.offset));
    let end = layout.next_word(start);
    page.select(Selection {
        anchor: Position::new(hit.node, start.0),
        caret: Position::new(hit.node, end.0),
    });
}

fn select_paragraph(page: &mut Page, hit: Position) {
    let length = page
        .document()
        .node(hit.node)
        .map_or(0, |node| node.text_length());
    page.select(Selection {
        anchor: Position::new(hit.node, 0),
        caret: Position::new(hit.node, length),
    });
}

fn color(color: Hsla) -> Color {
    let Rgba { r, g, b, a } = color.into();
    Color {
        red: r,
        green: g,
        blue: b,
        alpha: a,
    }
}

fn palette(theme: &Theme) -> Palette {
    Palette {
        page: color(theme.paper),
        text: color(theme.editor_text),
        caret: color(theme.accent),
        selection: color(theme.selection),
        matches: color(theme.accent_soft),
        line_numbers: color(theme.muted),
    }
}

impl CommandHost for EditorView {
    fn key_focus(&self, window: &Window, _: &App) -> Focus {
        if self.focus.is_focused(window) {
            Focus::Document
        } else {
            Focus::Dialog
        }
    }

    fn can_run(&self, command: &Command, _: &App) -> bool {
        EditorCommand::called(command.id).is_some() && self.page.meets(command.needs)
    }

    fn run_command(
        &mut self,
        command: &'static Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(command) = EditorCommand::called(command.id) {
            self.change(window, cx, |page| page.run(command));
        }
    }
}

impl Focusable for EditorView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for EditorView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let painted = view.clone();
        let painter = self.painter.clone();
        let focus = self.focus.clone();
        let reading = self.reading.clone();
        let described = view.clone();
        let follow = |view: &Entity<Self>| {
            let view = view.clone();
            move |asked: Option<&ActionData>, window: &mut Window, cx: &mut App| {
                if let Some(asked) = asked {
                    view.update(cx, |view, cx| view.follow_screen_reader(asked, window, cx));
                }
            }
        };
        div()
            .id("text")
            .role(Role::MultilineTextInput)
            .aria_label("Document")
            .on_a11y_action(AccessibleAction::SetTextSelection, follow(&described))
            .on_a11y_action(AccessibleAction::ReplaceSelectedText, follow(&described))
            .a11y_synthetic_children(move |tree| {
                if let Some((reading, on_screen)) = reading.borrow().as_ref() {
                    reading.describe(*on_screen, tree);
                }
            })
            .track_focus(&self.focus)
            .size_full()
            .overflow_hidden()
            .bg(Theme::of(cx).paper)
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(Self::run))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .on_mouse_move(cx.listener(Self::drag))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::release))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::release))
            .on_scroll(cx.listener(Self::scroll))
            .child(
                canvas(
                    move |bounds, window, cx| {
                        view.update(cx, |view, cx| view.frame(bounds, window, cx))
                    },
                    move |bounds, frame, window, cx| {
                        let input = ElementInputHandler::new(bounds, painted);
                        window.handle_input(&focus, input, cx);
                        let result = painter.borrow_mut().paint(&frame, bounds.origin, window);
                        if let Err(error) = result {
                            eprintln!("The page could not be drawn: {error}");
                        }
                    },
                )
                .size_full(),
            )
    }
}
