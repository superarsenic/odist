use super::aids::Aids;
use super::border_pull::{BorderPull, cursor_over};
use super::boxes::BoxCommand;
use super::commands::EditorCommand;
use super::comments::{CommentCommand, Remarks, Writer};
use super::contents::ContentsCommand;
use super::cursor::Cursor;
use super::footnotes::FootnoteCommand;
use super::image_files::can_drop;
use super::image_pull::{ImagePull, cursor_over_handle};
use super::images::ImageCommand;
use super::input_mode::InputMode;
use super::layout_pool::LayoutPool;
use super::links::LinkCommand;
use super::links::LinkEvent;
use super::mouse::{Drag, Grip, MenuWanted};
use super::naming::LabelWanted;
use super::notice::{Notice, Refusal};
use super::of_window::OfWindow;
use super::page::Page;
use super::pasting::{PasteWish, Pasting};
use super::pictures::{PictureWanted, Pictures};
use super::pointed::Target;
use super::reading::{OnScreen, Places, Reader, Reading};
use super::revisions::{Revised, RevisionsWanted};
use super::ruler::{self, RulerPull, ruler};
use super::scroll_bars::{ScrollPull, scroll_bars};
use super::sight::{Covered, Sight, Zoom};
use super::spelling::Spelled;
use super::tables::TableCommand;
use super::tag_list::OfferedTags;
use crate::commands::Run;
use crate::keys::CommandHost;
use crate::platform::language;
use crate::theme::Theme;
use gpui::accesskit::{ActionData, TextSelection};
use gpui::{
    AccessibleAction, App, AppContext, Bounds, Context, CursorStyle, DispatchPhase,
    ElementInputHandler, Entity, EventEmitter, FocusHandle, Focusable, Hsla, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels,
    Render, Rgba, Role, StatefulInteractiveElement, Styled, Subscription, Task, Window, WindowId,
    canvas, div, point, px, size,
};
use odist_commands::{Command, Condition, Focus};
use odist_core::style::BlockType;
use odist_core::{
    CharOffset, Id, LogEntry, PageSetup, Position, ResolvedStyles, Reviewer, RunningNames,
    Selection, Transaction,
};
use odist_layout::{
    Caret, FrameRequest, LineNumbers, MatchesIn, Overlays, Palette, PictureHandle, PictureState,
    RoomBeside, Sheet, TableBorder,
};
use odist_render::FramePainter;
use odist_scene::{Color, Frame, Point, Rectangle};
use odist_search::DocumentSearcher;
use odist_text::{Typesetter, WordOrder};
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CaretPage {
    pub number: u32,
    pub count: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypedOver(pub String);

struct Accepted {
    text: String,
    frames_left: u8,
}

pub struct EditorView {
    shown_in: WindowId,
    pub(super) page: Page,
    painter: Rc<RefCell<FramePainter>>,
    pictures: Pictures,
    pub(super) focus: FocusHandle,
    bounds: Bounds<Pixels>,
    pub(super) sight: Sight,
    pub(super) drag: Option<Drag>,
    pub(super) grip: Option<Grip>,
    pub(super) scroll_pull: Option<ScrollPull>,
    pub(super) ruler_pull: Option<RulerPull>,
    pub(super) border_pull: Option<BorderPull>,
    pub(super) border_below_mouse: Option<TableBorder>,
    pub(super) image_pull: Option<ImagePull>,
    pub(super) handle_below_mouse: Option<PictureHandle>,
    pub(super) target_below_mouse: Option<Target>,
    pub(super) wheel_towards_zoom: f32,
    accepted: Option<Accepted>,
    is_caret_shown: bool,
    starts_at_caret: bool,
    input_mode: InputMode,
    matches: Option<Arc<DocumentSearcher>>,
    covered_above: f32,
    shows_numbers: bool,
    keeps_line_in_middle: bool,
    blinking: Option<Task<()>>,
    pub(super) pasting: Pasting,
    pub(super) paste_bar: FocusHandle,
    pub(super) offered_tags: Option<OfferedTags>,
    pub(super) spelled: Spelled,
    pub(super) revised: Revised,
    pub(super) remarks: Remarks,
    pub(super) room_for_comments: Option<f32>,
    pub(super) hiding_copied: Option<Task<()>>,
    reader: Reader,
    reading: Rc<RefCell<Option<(Reading, OnScreen)>>>,
    pub(super) reviewer: Option<Arc<Reviewer>>,
    _focus_changes: [Subscription; 2],
    _writer_changes: [Subscription; 3],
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
                view.scroll_pull = None;
                view.drop_ruler_mark(cx);
                view.drop_border(cx);
                view.drop_image(cx);
                cx.notify();
            }),
        ];
        let shown_in = window.window_handle().window_id();
        let [usual_aids, own_aids] =
            Aids::observe(cx, |view: &mut Self, cx| view.follow_writer(cx));
        let writer_changes = [
            cx.observe_global::<Writer>(|view, cx| view.follow_writer(cx)),
            usual_aids,
            own_aids,
        ];
        let mut view = Self {
            shown_in,
            page,
            painter: Rc::default(),
            pictures: Pictures::default(),
            focus,
            bounds: Bounds::default(),
            sight: Sight::with_zoom(Zoom::in_window(shown_in, cx)),
            drag: None,
            grip: None,
            scroll_pull: None,
            ruler_pull: None,
            border_pull: None,
            border_below_mouse: None,
            image_pull: None,
            handle_below_mouse: None,
            target_below_mouse: None,
            wheel_towards_zoom: 0.0,
            accepted: None,
            is_caret_shown: true,
            starts_at_caret: false,
            input_mode: InputMode::default(),
            matches: None,
            covered_above: 0.0,
            shows_numbers: Aids::in_window(shown_in, cx).shows_numbers,
            keeps_line_in_middle: false,
            blinking: None,
            pasting: Pasting::default(),
            paste_bar: cx.focus_handle(),
            offered_tags: None,
            spelled: Spelled::default(),
            revised: Revised::default(),
            remarks: Remarks::default(),
            room_for_comments: None,
            hiding_copied: None,
            reader: Reader::new(Places::OF_THIS_SYSTEM),
            reading: Rc::default(),
            reviewer: None,
            _focus_changes: focus_changes,
            _writer_changes: writer_changes,
        };
        view.follow_writer(cx);
        view
    }

    pub fn worn<T: OfWindow>(&self, cx: &App) -> T {
        T::in_window(self.shown_in, cx)
    }

    pub fn beside(
        source: &Entity<Self>,
        typesetter: Typesetter,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        let shown = source.read(cx);
        let page = shown.page.for_another_view(typesetter);
        let pictures = shown.pictures.clone();
        let pasting = shown.pasting.for_another_view();
        cx.new(|cx| Self {
            pictures,
            pasting,
            starts_at_caret: true,
            ..Self::new(page, window, cx)
        })
    }

    pub fn follow_other_views(&mut self, cx: &mut Context<Self>) {
        if self.page.has_news() {
            self.drop_ruler_mark(cx);
            self.drop_border(cx);
            self.drop_image(cx);
            self.pasting.withdraw_offer();
            self.page.follow_other_views();
            cx.notify();
        }
    }

    pub fn page(&self) -> &Page {
        &self.page
    }

    pub fn page_of_caret(&mut self) -> Option<CaretPage> {
        let sheet = Sheet::Pages(self.page.paper()?.clone());
        let caret = self.page.selection().caret;
        let layout = self.page.layout_mut();
        layout.set_sheet(sheet);
        let count = layout.page_count()?.pages;
        let number = layout.page_of(caret)? + 1;
        Some(CaretPage {
            number,
            count: count.max(number),
        })
    }

    pub fn wear(
        &mut self,
        styles: &Arc<ResolvedStyles>,
        (setup, names): (&PageSetup, RunningNames),
        cx: &mut Context<Self>,
    ) {
        if self.page.styles().generation() != styles.generation() {
            self.page.set_styles(Arc::clone(styles));
        }
        self.page.set_setup(setup);
        self.page.set_running_names(names);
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

    pub fn put_extension_block(
        &mut self,
        kind: &BlockType,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change(window, cx, |page| page.put_extension_block(kind));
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

    pub(super) fn covered_above(&self) -> f32 {
        self.covered_above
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
        self.page.leave_accepted_view();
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
        self.follow_other_views(cx);
        self.page.leave_accepted_view();
        self.drop_ruler_mark(cx);
        self.drop_border(cx);
        self.drop_image(cx);
        self.point_at(None, cx);
        self.revised.forget_pointed();
        self.remarks.pointed = None;
        self.page.leave_signs(self.worn::<Aids>(cx).leaves_signs);
        if let Err(refusal) = change(&mut self.page) {
            if let Refusal::Damaged(error) = &refusal {
                eprintln!("The text could not be changed: {error}");
            }
            cx.emit(Notice::from(&refusal));
        }
        self.follow_caret();
        self.close_outdated_paste_looks(window, cx);
        if self.offered_tags.is_some() {
            self.offer_tags(cx);
        }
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
        if self.keeps_line_in_middle && self.drag.is_none() {
            self.put_caret_in_middle();
        } else if !self.sight.shows_lines_from(caret.y, caret.bottom()) {
            self.sight.return_to_ends();
        }
    }

    fn put_caret_in_middle(&mut self) {
        let caret = self.page.selection().caret;
        self.page.layout_mut().centre(caret);
        let Some(caret) = self.shown_caret() else {
            return;
        };
        let middle = (self.page.room_above() + self.sight.layout_height()) / 2.0;
        let line = f32::midpoint(caret.y, caret.bottom());
        self.sight.put_line_at(line, middle, self.page.layout_mut());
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

    fn is_caret_in_sight(&mut self) -> bool {
        let caret = self.shown_caret();
        caret.is_some_and(|caret| self.sight.shows_lines_from(caret.y, caret.bottom()))
    }

    fn apply_zoom(&mut self, zoom: Zoom) {
        if self.sight.is_empty() {
            self.sight.set_zoom(zoom);
            self.keep_room_above();
            return;
        }
        let was_caret_shown = self.is_caret_in_sight();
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
        let room = self.page.layout().room_beside_sheet(self.shows_numbers);
        RoomBeside {
            right: self
                .room_for_comments
                .map_or(room.right, |wanted| wanted.max(room.right)),
            ..room
        }
    }

    fn make_room_for_comments(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let left = self.room_beside_sheet().left;
        let wanted = self.room_beside_for_comments(left, cx);
        if wanted != self.room_for_comments {
            self.room_for_comments = wanted;
            self.fit_page();
            window.invalidate_character_coordinates();
            cx.on_next_frame(window, |_, _, cx| cx.notify());
        }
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
                    let is_shown = !view.is_caret_shown || !Cursor::of(cx).blinks;
                    if is_shown != view.is_caret_shown {
                        view.is_caret_shown = is_shown;
                        cx.notify();
                    }
                });
                if blinked.is_err() {
                    return;
                }
            }
        }));
        cx.notify();
    }

    pub fn accept_composition(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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

    pub(super) fn origin(&self) -> Point {
        self.sight.origin(self.page.paper())
    }

    pub(super) fn area(&self) -> Bounds<Pixels> {
        self.bounds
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
        let is_lower = bounds.size.height < self.bounds.size.height;
        let aids = self.worn::<Aids>(cx);
        let was_in_middle = self.keeps_line_in_middle;
        self.keeps_line_in_middle = aids.keeps_line_in_middle;
        if was_in_middle && !self.keeps_line_in_middle {
            self.sight.return_to_ends();
        }
        let is_newly_placed = was_in_middle != self.keeps_line_in_middle
            || (self.keeps_line_in_middle && bounds.size != self.bounds.size);
        let keeps_caret = is_newly_placed || (is_lower && self.is_caret_in_sight());
        self.bounds = bounds;
        self.sight
            .resize(bounds.size.width.into(), bounds.size.height.into());
        self.shows_numbers = aids.shows_numbers;
        self.page.arrange(aids.arrangement());
        let zoom = self.worn::<Zoom>(cx);
        if zoom.is_same(self.sight.zoom()) {
            self.fit_page();
        } else {
            self.apply_zoom(zoom);
            self.fit_page();
        }
        self.make_room_for_comments(window, cx);
        let starts_at_caret = !self.sight.is_empty() && std::mem::take(&mut self.starts_at_caret);
        if starts_at_caret || keeps_caret {
            self.page.show_caret();
            self.follow_caret();
        }
        let pool = LayoutPool {
            background: cx.background_executor().clone(),
            app: cx.to_async(),
            view: cx.weak_entity(),
            take_finished: Self::take_finished_layout,
        };
        self.follow_spelling(window, cx);
        self.read_aloud(window, cx);
        let layout = self.page.layout_mut();
        layout.number_headings();
        layout.continue_in_background(&pool, &(Arc::new(|| ()) as _));
        let is_focused = self.focus.is_focused(window);
        let cursor = Cursor::of(cx);
        let is_accepted_shown = self.page.shows_accepted();
        let has_caret = is_focused && self.is_caret_shown && !is_accepted_shown;
        let caret = has_caret.then(|| Caret {
            position: self.page.selection().caret,
            shape: self.input_mode.caret(cursor.shape),
            thickness: cursor.thickness,
        });
        let layout = self.page.layout();
        for asset in self.pictures.start_loading(layout.visible_pictures()) {
            cx.emit(PictureWanted(asset));
        }
        let theme = Theme::of(cx);
        let unknown_in = |node| self.unknown_words_in(node);
        let shown_matches = self.matches.as_ref().filter(|_| !is_accepted_shown);
        let matches_in = |node| self.matches_in(node);
        let has_pages = self.page.paper().is_some();
        let palette = Palette {
            caret: color(cursor.color_on(&theme.page_colors(has_pages))),
            ..palette(&theme, has_pages)
        };
        let request = FrameRequest {
            origin: self.origin(),
            scale: window.scale_factor() * self.sight.zoom().scale(),
            palette: &palette,
            overlays: Overlays {
                selection: (!is_accepted_shown).then(|| self.page.selection()),
                whole_cells: self.input_mode.selects_whole_cells(),
                caret,
                matches: shown_matches.map(|_| &matches_in as MatchesIn<'_>),
                unknown_words: (!is_accepted_shown).then_some(&unknown_in as MatchesIn<'_>),
                table_guides: aids.shows_table_guides,
                in_full_color: (aids.dims_others && !is_accepted_shown)
                    .then(|| self.page.selection()),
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
        if is_accepted_shown {
            return frame;
        }
        self.mark_revisions(&mut frame, cx);
        self.mark_comments(&mut frame, cx);
        self.mark_changes(&mut frame, cx);
        self.mark_copied(&mut frame, cx);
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

    pub(crate) fn run_command_of_text(
        &mut self,
        command: EditorCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.run_in_offered_tags(command, window, cx) {
            return;
        }
        let is_composing = self.page.composed_text().is_some();
        let is_deletion = matches!(
            command,
            EditorCommand::DeleteBackward
                | EditorCommand::DeleteForward
                | EditorCommand::DeleteWordBackward
                | EditorCommand::DeleteWordForward
        );
        match command {
            EditorCommand::Copy | EditorCommand::Cut | EditorCommand::Paste(_) if is_composing => {}
            EditorCommand::Comment(command) => self.run_on_comment(command, window, cx),
            EditorCommand::Change(command) => self.run_on_change(command, window, cx),
            EditorCommand::Contents(ContentsCommand::Open) => cx.emit(LinkEvent::ChooseHeading),
            EditorCommand::Copy => {
                self.copy(cx);
            }
            EditorCommand::Cut => self.cut(window, cx),
            EditorCommand::Paste(wish) => self.paste(wish, window, cx),
            EditorCommand::Box(BoxCommand::Label) => {
                if !is_composing {
                    self.ask_for_label(cx);
                }
            }
            EditorCommand::Image(ImageCommand::Insert(_) | ImageCommand::Describe)
                if is_composing => {}
            EditorCommand::Image(ImageCommand::Insert(form)) => {
                self.choose_images(form, window, cx);
            }
            EditorCommand::Image(ImageCommand::Describe) => self.ask_for_description(cx),
            EditorCommand::Footnote(FootnoteCommand::Insert) if !is_composing => {
                self.insert_footnote(window, cx);
            }
            EditorCommand::Link(asked @ (LinkCommand::Edit | LinkCommand::Open)) => {
                if !is_composing {
                    self.ask_about_link(asked, cx);
                }
            }
            EditorCommand::Table(TableCommand::PasteNested) => {
                if !is_composing {
                    self.paste(PasteWish::Nested, window, cx);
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
        if is_deletion {
            self.typed_at_caret();
        }
    }
}

impl EditorView {
    pub fn leave_accepted_view(&mut self, cx: &mut Context<Self>) -> bool {
        let was_shown = self.page.leave_accepted_view();
        if was_shown {
            cx.notify();
        }
        was_shown
    }

    fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let is_plain = !event.keystroke.modifiers.modified();
        let is_escape = event.keystroke.key == "escape" && is_plain;
        if is_escape
            && (self.drop_ruler_mark(cx)
                || self.leave_accepted_view(cx)
                || self.close_offered_tags(cx)
                || self.close_paste_looks(window, cx)
                || self.close_floating_comment(cx)
                || self.return_from_footnote(window, cx))
        {
            cx.stop_propagation();
        } else {
            self.press_menu_key(event, window, cx);
        }
    }
}

impl EventEmitter<Notice> for EditorView {}
impl EventEmitter<LabelWanted> for EditorView {}
impl EventEmitter<MenuWanted> for EditorView {}
impl EventEmitter<PictureWanted> for EditorView {}
impl EventEmitter<ZoomStep> for EditorView {}
impl EventEmitter<TypedOver> for EditorView {}
impl EventEmitter<RevisionsWanted> for EditorView {}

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

pub(super) fn color(color: Hsla) -> Color {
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
        unknown_words: color(page.failed),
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

    fn can_run(&self, command: &Command, cx: &App) -> bool {
        if command.needs == Condition::OnOfferedTag {
            return self.has_offered_tags();
        }
        let is_offered = |command: &EditorCommand| {
            let aids = self.worn::<Aids>(cx);
            match command {
                EditorCommand::Comment(CommentCommand::Revise) => {
                    aids.offers_review && aids.shows_revisions
                }
                EditorCommand::Comment(_) | EditorCommand::Change(_) => aids.offers_review,
                _ => true,
            }
        };
        EditorCommand::called(command.id)
            .filter(is_offered)
            .filter(|_| !command.needs.is_typing() || self.input_mode.takes_text())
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let paste_bar = self.paste_bar(window, cx);
        let paste_bar = paste_bar.map(|bar| bar.element(&self.paste_bar.clone(), cx));
        let revisions = self.revision_marks(paste_bar.is_some(), cx);
        let comments = self.comment_cards(window, cx);
        let offered_tags = self.tag_list(window, cx);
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
        let text = div()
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
                let over_handle = self.handle_at_hand().map(cursor_over_handle);
                over_handle
                    .or_else(|| self.border_at_hand().map(cursor_over))
                    .or_else(|| {
                        let may_follow = window.modifiers().secondary(cx);
                        self.cursor_over_target(may_follow)
                    })
                    .unwrap_or(CursorStyle::IBeam)
            })
            .on_action(cx.listener(Self::run))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::press))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::press_for_menu))
            .on_key_down(cx.listener(Self::press_key))
            .on_modifiers_changed(cx.listener(Self::follow_modifiers))
            .on_scroll(cx.listener(Self::scroll))
            .can_drop(|dragged, _, _| can_drop(dragged))
            .on_drop(cx.listener(Self::drop_files))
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
            .child(scroll_bars(cx.entity()).top_0().left_0())
            .children(revisions)
            .children(paste_bar)
            .children(offered_tags);
        let shown_ruler = self
            .worn::<Aids>(cx)
            .shows_ruler
            .then(|| ruler(cx.entity()));
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .children(
                shown_ruler
                    .is_some()
                    .then(|| div().flex_none().h(px(ruler::height()))),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .child(text)
                    .children(comments),
            )
            .children(shown_ruler)
    }
}
