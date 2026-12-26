use super::aids::Aids;
use super::border_pull::{BorderPull, cursor_over};
use super::commands::EditorCommand;
use super::input_mode::InputMode;
use super::layout_pool::LayoutPool;
use super::mouse::{Drag, Grip, MenuWanted};
use super::notice::{Notice, Refusal};
use super::page::{Page, with_plain_line_ends};
use super::pictures::{PictureWanted, Pictures};
use super::reading::{OnScreen, Places, Reader, Reading};
use super::sight::{Covered, Sight, Zoom};
use super::tables::TableCommand;
use crate::commands::Run;
use crate::keys::CommandHost;
use crate::platform::{clipboard, language};
use crate::theme::Theme;
use gpui::accesskit::{ActionData, TextSelection};
use gpui::{
    AccessibleAction, App, Bounds, Context, CursorStyle, DispatchPhase, ElementInputHandler,
    Entity, EventEmitter, FocusHandle, Focusable, Hsla, InteractiveElement, IntoElement,
    MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Render, Rgba, Role,
    StatefulInteractiveElement, Styled, Subscription, Task, Window, canvas, div, point, px, size,
};
use scribe_commands::{Command, Condition, Focus};
use scribe_core::{
    CharOffset, Id, LogEntry, PageSetup, Position, ResolvedStyles, Selection, Transaction,
};
use scribe_layout::{
    Caret, FrameRequest, LineNumbers, MatchesIn, Overlays, Palette, PictureState, RoomBeside,
    TableBorder,
};
use scribe_render::FramePainter;
use scribe_scene::{Color, Frame, Point, Rectangle};
use scribe_search::DocumentSearcher;
use scribe_text::WordOrder;
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

const FRAMES_WITHOUT_INPUT: u8 = 1;
const BLINK_TIME: Duration = Duration::from_millis(530);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZoomStep {
    In,
    Out,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypedOver(pub String);

struct Accepted {
    text: String,
    frames_left: u8,
}

pub struct EditorView {
    pub(super) page: Page,
    painter: Rc<RefCell<FramePainter>>,
    pictures: Pictures,
    pub(super) focus: FocusHandle,
    bounds: Bounds<Pixels>,
    pub(super) sight: Sight,
    pub(super) drag: Option<Drag>,
    pub(super) grip: Option<Grip>,
    pub(super) border_pull: Option<BorderPull>,
    pub(super) border_below_mouse: Option<TableBorder>,
    pub(super) wheel_towards_zoom: f32,
    accepted: Option<Accepted>,
    is_caret_shown: bool,
    input_mode: InputMode,
    matches: Option<Arc<DocumentSearcher>>,
    covered_above: f32,
    shows_numbers: bool,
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
                view.drag = None;
                view.grip = None;
                view.drop_border(cx);
                cx.notify();
            }),
        ];
        Self {
            page,
            painter: Rc::default(),
            pictures: Pictures::default(),
            focus,
            bounds: Bounds::default(),
            sight: Sight::with_zoom(Zoom::of(cx)),
            drag: None,
            grip: None,
            border_pull: None,
            border_below_mouse: None,
            wheel_towards_zoom: 0.0,
            accepted: None,
            is_caret_shown: true,
            input_mode: InputMode::default(),
            matches: None,
            covered_above: 0.0,
            shows_numbers: Aids::of(cx).shows_numbers,
            blinking: None,
            reader: Reader::new(Places::OF_THIS_SYSTEM),
            reading: Rc::default(),
            _focus_changes: focus_changes,
        }
    }

    pub fn page(&self) -> &Page {
        &self.page
    }

    pub fn wear(
        &mut self,
        styles: &Arc<ResolvedStyles>,
        setup: &PageSetup,
        cx: &mut Context<Self>,
    ) {
        if self.page.styles().generation() != styles.generation() {
            self.page.set_styles(Arc::clone(styles));
        }
        self.page.set_setup(setup);
        cx.notify();
    }

    pub fn take_changes(&mut self) -> Vec<LogEntry> {
        self.page.take_changes()
    }

    pub fn finish_composing(&mut self, cx: &mut Context<Self>) {
        if let Err(refusal) = self.page.accept_composition() {
            cx.emit(Notice::from(&refusal));
        }
        cx.notify();
    }

    pub fn pictures_ready(&self) -> usize {
        self.pictures.ready()
    }

    pub fn set_picture(&mut self, asset: &str, picture: PictureState, cx: &mut Context<Self>) {
        self.pictures.set(asset, picture);
        cx.notify();
    }

    pub fn load_missing_pictures_again(&mut self, cx: &mut Context<Self>) {
        self.pictures.forget_missing();
        cx.notify();
    }

    pub fn with_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Page),
    ) {
        self.change(window, cx, |page| {
            change(page);
            Ok(())
        });
    }

    pub fn input_mode(&self) -> InputMode {
        self.input_mode
    }

    pub fn set_input_mode(&mut self, mode: InputMode, cx: &mut Context<Self>) {
        if self.input_mode != mode {
            self.input_mode = mode;
            self.restart_blinking(cx);
        }
    }

    pub fn set_matches(
        &mut self,
        matches: Option<Arc<DocumentSearcher>>,
        covered_above: f32,
        cx: &mut Context<Self>,
    ) {
        let are_same = match (&self.matches, &matches) {
            (Some(shown), Some(wanted)) => Arc::ptr_eq(shown, wanted),
            (None, None) => true,
            _ => false,
        };
        if !are_same || covered_above != self.covered_above {
            self.matches = matches;
            self.covered_above = covered_above;
            self.keep_room_above();
            cx.notify();
        }
    }

    fn keep_room_above(&mut self) {
        let height = self.covered_above / self.sight.zoom().scale();
        self.page.cover_above(height);
    }

    pub fn matches_in(&self, node: Id) -> Vec<Range<CharOffset>> {
        let ranges = self.matches.iter().flat_map(|found| found.matches_in(node));
        ranges.map(|range| range.start..range.end).collect()
    }

    pub fn commit(&mut self, edit: Transaction, window: &mut Window, cx: &mut Context<Self>) {
        self.change(window, cx, |page| page.commit_as_given(edit));
    }

    pub fn scroll_to(&mut self, top: f64, cx: &mut Context<Self>) {
        self.sight.return_to_ends();
        self.page.layout_mut().scroll_to(top);
        cx.notify();
    }

    pub fn step<R>(&mut self, cx: &mut Context<Self>, step: impl FnOnce(&mut Page) -> R) -> R {
        cx.notify();
        step(&mut self.page)
    }

    pub fn take_edits(&mut self) -> Vec<Arc<Transaction>> {
        self.page.take_edits()
    }

    pub fn apply_for_engine(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Page) -> Result<(), Refusal>,
    ) -> Option<Arc<Transaction>> {
        let earlier = self.page.edit_count();
        self.change(window, cx, change);
        self.page.take_edit_since(earlier)
    }

    pub(super) fn type_over(&mut self, text: Option<String>, cx: &mut Context<Self>) -> bool {
        let types_over = self.input_mode == InputMode::TypingOver;
        if types_over {
            let composed = self.page.take_composition();
            if let Some(text) = text.or(composed).filter(|text| !text.is_empty()) {
                cx.emit(TypedOver(text));
            }
            cx.notify();
        }
        types_over
    }

    pub fn format(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Page) -> Result<(), Refusal>,
    ) {
        if self.page.composed_text().is_none() {
            self.change(window, cx, change);
        }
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
        change: impl FnOnce(&mut Page) -> Result<(), Refusal>,
    ) {
        self.drop_border(cx);
        if let Err(refusal) = change(&mut self.page) {
            if let Refusal::Damaged(error) = &refusal {
                eprintln!("The text could not be changed: {error}");
            }
            cx.emit(Notice::from(&refusal));
        }
        self.follow_caret();
        window.invalidate_character_coordinates();
        self.restart_blinking(cx);
    }

    fn follow_caret(&mut self) {
        if !self.page.take_wish_to_show_caret() || self.sight.is_empty() {
            return;
        }
        let Some(caret) = self.shown_caret() else {
            return;
        };
        self.bring_sideways(caret);
        if !self.sight.shows_lines_from(caret.y, caret.bottom()) {
            self.sight.return_to_ends();
        }
    }

    pub(super) fn shown_caret(&mut self) -> Option<Rectangle> {
        let caret = self.page.selection().caret;
        self.page.layout_mut().caret_rectangle(caret)
    }

    pub fn set_zoom(&mut self, zoom: Zoom, window: &mut Window, cx: &mut Context<Self>) {
        if !zoom.is_same(self.sight.zoom()) {
            self.apply_zoom(zoom);
            window.invalidate_character_coordinates();
            cx.notify();
        }
    }

    fn apply_zoom(&mut self, zoom: Zoom) {
        if self.sight.is_empty() {
            self.sight.set_zoom(zoom);
            self.keep_room_above();
            return;
        }
        let caret = self.shown_caret();
        let was_caret_shown =
            caret.is_some_and(|caret| self.sight.shows_lines_from(caret.y, caret.bottom()));
        self.sight.set_zoom(zoom);
        self.keep_room_above();
        self.fit_page();
        if was_caret_shown {
            self.page.show_caret();
            self.follow_caret();
        }
    }

    pub fn fit_width_or_go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Zoom {
        let (zoom, side) = self.sight.fit_width_or_go_back(self.page.paper());
        self.apply_zoom(zoom);
        self.sight.put_side(side, self.page.paper());
        window.invalidate_character_coordinates();
        cx.notify();
        zoom
    }

    pub fn covered(&self) -> Covered {
        self.sight.covered()
    }

    pub fn cover(&mut self, covered: Covered, window: &mut Window, cx: &mut Context<Self>) {
        if covered == self.sight.covered() {
            return;
        }
        let caret = self.shown_caret();
        let was_caret_shown =
            caret.is_some_and(|caret| self.sight.shows_lines_from(caret.y, caret.bottom()));
        self.sight.cover(covered, self.page.paper());
        if let Some(caret) = caret.filter(|_| was_caret_shown && !self.sight.is_empty()) {
            self.bring_sideways(caret);
        }
        window.invalidate_character_coordinates();
        cx.notify();
    }

    fn bring_sideways(&mut self, caret: Rectangle) {
        self.sight
            .bring_sideways(caret.x, caret.right(), caret.height, self.page.paper());
    }

    pub fn centre_pages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sight.centre(self.page.paper());
        window.invalidate_character_coordinates();
        cx.notify();
    }

    fn fit_page(&mut self) {
        let room = self.room_beside_sheet();
        self.fit_page_with(room);
        let room_now = self.room_beside_sheet();
        if room_now != room {
            self.fit_page_with(room_now);
        }
    }

    fn room_beside_sheet(&self) -> RoomBeside {
        self.page.layout().room_beside_sheet(self.shows_numbers)
    }

    fn fit_page_with(&mut self, room: RoomBeside) {
        self.sight.leave_room(room);
        self.sight.settle(self.page.paper());
        self.page
            .set_gap_between_pages(self.sight.gap_between_pages());
        self.page
            .fit(self.sight.column_width(), self.sight.layout_height());
        self.sight.keep_place_beyond_ends(self.page.layout_mut());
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

    pub(super) fn accept_composition(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
        self.sight.origin(self.page.paper())
    }

    pub(super) fn view_height(&self) -> f32 {
        self.bounds.size.height.into()
    }

    pub(super) fn below_top(&self, place: gpui::Point<Pixels>) -> f32 {
        (place.y - self.bounds.origin.y).into()
    }

    pub(super) fn is_over_text(&self, place: gpui::Point<Pixels>) -> bool {
        self.bounds.contains(&place)
    }

    pub(super) fn on_page(&self, place: gpui::Point<Pixels>) -> Point {
        let inside = place - self.bounds.origin;
        let (origin, scale) = (self.origin(), self.sight.zoom().scale());
        Point {
            x: f32::from(inside.x) / scale - origin.x,
            y: f32::from(inside.y) / scale - origin.y,
        }
    }

    pub fn in_window(&self, area: Rectangle) -> Bounds<Pixels> {
        let (origin, scale) = (self.origin(), self.sight.zoom().scale());
        let corner = point(
            px((area.x + origin.x) * scale),
            px((area.y + origin.y) * scale),
        );
        Bounds::new(
            self.bounds.origin + corner,
            size(px(area.width * scale), px(area.height * scale)),
        )
    }

    pub(super) fn take_finished_layout(&mut self, cx: &mut Context<Self>) {
        if self.page.layout_mut().take_finished().changed {
            cx.notify();
        }
    }

    pub(super) fn frame(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Frame {
        self.count_frame_without_input(window, cx);
        self.bounds = bounds;
        self.sight
            .resize(bounds.size.width.into(), bounds.size.height.into());
        let aids = Aids::of(cx);
        self.shows_numbers = aids.shows_numbers;
        let zoom = Zoom::of(cx);
        if zoom.is_same(self.sight.zoom()) {
            self.fit_page();
        } else {
            self.apply_zoom(zoom);
            self.fit_page();
        }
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
            shape: self.input_mode.caret(),
        });
        let layout = self.page.layout();
        for asset in self.pictures.start_loading(layout.visible_pictures()) {
            cx.emit(PictureWanted(asset));
        }
        let theme = Theme::of(cx);
        let matches_in = |node| self.matches_in(node);
        let request = FrameRequest {
            origin: self.origin(),
            scale: window.scale_factor() * self.sight.zoom().scale(),
            palette: &palette(&theme, self.page.paper().is_some()),
            overlays: Overlays {
                selection: Some(self.page.selection()),
                whole_cells: self.input_mode.selects_whole_cells(),
                caret,
                matches: self.matches.as_ref().map(|_| &matches_in as MatchesIn<'_>),
                table_guides: aids.shows_table_guides,
            },
        };
        let mut frame =
            layout.frame_with_pictures(&request, &|asset| self.pictures.state_of(asset));
        if aids.shows_numbers {
            let numbers = LineNumbers {
                caret: self.page.selection().caret,
                counts_from_caret: aids.counts_from_caret,
                paragraph_bars: aids.shows_bars,
                color: color(theme.muted),
                current: color(theme.text),
                zoom: self.sight.zoom().scale(),
            };
            layout.draw_line_numbers(&mut frame, &request, &numbers);
        }
        frame
    }

    fn read_aloud(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let reading = window
            .is_a11y_active()
            .then(|| self.reader.read(&mut self.page));
        for (node, position) in reading.iter().flat_map(Reading::starts) {
            let view = cx.weak_entity();
            window.on_a11y_action(node, AccessibleAction::ScrollIntoView, move |_, _, cx| {
                let _ = view.update(cx, |view, cx| view.scroll_to_place(position, cx));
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
        let zoom = self.sight.zoom().scale();
        OnScreen {
            origin: Point {
                x: f32::from(corner.x) / zoom,
                y: f32::from(corner.y) / zoom,
            },
            scale: window.scale_factor() * zoom,
        }
    }

    fn scroll_to_place(&mut self, position: Position, cx: &mut Context<Self>) {
        self.sight.return_to_ends();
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
            Some(command) => self.run_command_of_text(command, window, cx),
            None => cx.propagate(),
        }
    }

    fn copy(&mut self, cx: &mut Context<Self>) -> bool {
        let copied =
            clipboard(cx).zip(self.page.copied_text(self.input_mode.selects_whole_cells()));
        if let Some((clipboard, text)) = &copied {
            clipboard.write_text(text.clone(), cx);
        }
        copied.is_some()
    }

    fn erase_what_was_copied(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let kept = clipboard(cx).and_then(|clipboard| clipboard.read_text(cx));
        let kept = kept.as_deref().map(with_plain_line_ends);
        if kept
            == self
                .page
                .copied_text(self.input_mode.selects_whole_cells())
                .as_deref()
                .map(with_plain_line_ends)
        {
            self.change(window, cx, Page::erase_selection);
        } else {
            cx.emit(Notice::NotCut);
        }
    }

    pub(crate) fn run_command_of_text(
        &mut self,
        command: EditorCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_composing = self.page.composed_text().is_some();
        match command {
            EditorCommand::Copy | EditorCommand::Cut | EditorCommand::Paste if is_composing => {}
            EditorCommand::Copy => {
                self.copy(cx);
            }
            EditorCommand::Cut => {
                if self.copy(cx) {
                    self.erase_what_was_copied(window, cx);
                }
            }
            EditorCommand::Paste => {
                let text = clipboard(cx).and_then(|clipboard| clipboard.read_text(cx));
                if let Some(text) = text {
                    self.change(window, cx, |page| page.paste(&text));
                }
            }
            EditorCommand::Table(TableCommand::PasteNested) => {
                let text = clipboard(cx).and_then(|clipboard| clipboard.read_text(cx));
                if let Some(text) = text.filter(|_| !is_composing) {
                    self.change(window, cx, |page| page.paste_nested(&text));
                }
            }
            EditorCommand::Table(TableCommand::NextCell) if !is_composing => {
                let may_add_row = self.input_mode.takes_text();
                self.change(window, cx, |page| page.go_to_next_cell(may_add_row));
            }
            EditorCommand::Table(TableCommand::Sort(order)) if !is_composing => {
                let words = WordOrder::of_language(language(cx).preferred().as_deref());
                self.change(window, cx, |page| page.sort_rows(order, &words));
            }
            _ => self.change(window, cx, |page| page.run(command)),
        }
    }
}

impl EventEmitter<Notice> for EditorView {}
impl EventEmitter<MenuWanted> for EditorView {}
impl EventEmitter<PictureWanted> for EditorView {}
impl EventEmitter<ZoomStep> for EditorView {}
impl EventEmitter<TypedOver> for EditorView {}

fn follow_drag(view: &Entity<EditorView>, window: &mut Window) {
    let moved = view.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase == DispatchPhase::Bubble {
            moved.update(cx, |view, cx| view.move_mouse(event, window, cx));
        }
    });
    let released = view.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture {
            released.update(cx, |view, cx| view.release(event, window, cx));
        }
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

pub(crate) fn palette(theme: &Theme, has_pages: bool) -> Palette {
    let page = theme.page_colors(has_pages);
    Palette {
        page: color(page.paper),
        text: color(page.text),
        caret: color(page.accent),
        selection: color(page.selection),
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
        EditorCommand::called(command.id)
            .filter(|_| command.needs != Condition::CanType || self.input_mode.takes_text())
            .is_some_and(|known| self.page.can_run(known, command.needs))
    }

    fn run_command(
        &mut self,
        command: &'static Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(command) = EditorCommand::called(command.id) {
            self.run_command_of_text(command, window, cx);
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
            .bg(if self.page.paper().is_some() {
                Theme::of(cx).desk
            } else {
                Theme::of(cx).page_colors(false).paper
            })
            .cursor(if self.grip.as_ref().is_some_and(Grip::is_moving) {
                CursorStyle::ClosedHand
            } else {
                self.border_at_hand()
                    .map_or(CursorStyle::IBeam, cursor_over)
            })
            .on_action(cx.listener(Self::run))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::press))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::press_for_menu))
            .on_key_down(cx.listener(Self::press_menu_key))
            .on_scroll(cx.listener(Self::scroll))
            .child(
                canvas(
                    move |bounds, window, cx| {
                        view.update(cx, |view, cx| view.frame(bounds, window, cx))
                    },
                    move |bounds, frame, window, cx| {
                        follow_drag(&painted, window);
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
