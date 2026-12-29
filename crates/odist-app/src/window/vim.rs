use super::carried_pictures::pictures_in;
use super::main_window::MainWindow;
use super::search::is_backward;
use super::trail::Stop;
use crate::editor::{EditorCommand, EditorView, InputMode, Page};
use crate::keys::{CommandHost, Keys, TIME_FOR_NEXT_KEY};
use crate::platform::clipboard;
use gpui::{Context, Entity, Task, Window};
use odist_commands::{Command, KeyPress, LocalCommand};
use odist_core::{Document, Position, Selection, StyleRef, Transaction};
use odist_interchange::{Cancel, read_fragment};
use odist_search::{CharRange, Options};
use odist_vim::{Direction, Engine, Host, Mode, OPERATOR, Passage, ScreenPlace, SearchQuery};
use odist_workspace::Switch;
use std::sync::Arc;

const OPEN_LINK: [&str; 2] = ["editor.link.open", "editor.contents.open"];
const FIRST_PRINTED: char = ' ';
const CONTROL_NAMES_FROM: u32 = '@' as u32;

#[derive(Default)]
pub struct Vim {
    engine: Engine,
    message: String,
    waiting: Option<Task<()>>,
}

pub struct VimStatus {
    pub mode: &'static str,
    pub is_typing: bool,
    pub text: String,
}

impl Vim {
    pub fn say(&mut self, message: String) {
        self.message = message;
    }

    pub fn note_search(&mut self, pattern: Option<&str>) {
        self.engine.note_search(pattern);
    }

    pub fn note_command(&mut self, id: &str) {
        self.engine.note_command(id);
    }

    fn input_mode(&self) -> InputMode {
        match self.engine.mode() {
            Mode::Insert => InputMode::Typing,
            Mode::Replace => InputMode::TypingOver,
            Mode::CommandLine => InputMode::CommandLine,
            Mode::VisualCells => InputMode::Cells,
            Mode::Normal | Mode::Visual | Mode::VisualLine => InputMode::Commands,
        }
    }

    fn status(&self) -> VimStatus {
        let mode = self.engine.mode();
        VimStatus {
            mode: mode.name(),
            is_typing: mode.is_typing(),
            text: if mode == Mode::CommandLine {
                format!(":{}", self.engine.command_line())
            } else if !self.message.is_empty() {
                self.message.clone()
            } else if let (true, Some(name)) = (
                self.engine.waiting_keys().is_empty(),
                self.engine.recorded_macro(),
            ) {
                format!("Recording @{name}")
            } else {
                self.pending_keys()
            },
        }
    }

    fn pending_keys(&self) -> String {
        let keys = &self.engine.waiting_keys();
        match keys.split_first() {
            Some((leader, rest)) if self.engine.is_in_leader_sequence() => {
                let name = if *leader == ' ' {
                    "Space".to_owned()
                } else {
                    leader.to_string()
                };
                format!("{name} {}", written(rest)).trim_end().to_owned()
            }
            _ => match self.engine.operator_command() {
                Some(id) if keys.contains(&OPERATOR) => {
                    let title = Command::find(id).map_or(id, |command| command.title);
                    let others: Vec<char> = keys
                        .iter()
                        .copied()
                        .filter(|key| *key != OPERATOR)
                        .collect();
                    format!("{title} {}", written(&others))
                        .trim_end()
                        .to_owned()
                }
                _ => written(keys),
            },
        }
    }
}

pub(super) fn written(keys: &[char]) -> String {
    let mut text = String::new();
    for key in keys {
        let name = char::from_u32(u32::from(*key) + CONTROL_NAMES_FROM);
        match name.filter(|_| *key < FIRST_PRINTED) {
            Some(name) => text.extend(['^', name]),
            None => text.push(*key),
        }
    }
    text
}

impl MainWindow {
    pub(super) fn offers_vim(&self, cx: &gpui::App) -> bool {
        let settings = self.project().read(cx).settings();
        settings.is_some_and(|settings| settings.is_in_use(Switch::VimExtension))
    }

    pub(super) fn has_vim(&self, cx: &gpui::App) -> bool {
        let settings = self.project().read(cx).settings();
        settings.is_some_and(|settings| settings.is_on(Switch::Vim))
    }

    pub(super) fn vim_status(&self, cx: &gpui::App) -> Option<VimStatus> {
        self.has_vim(cx).then(|| self.vim.status())
    }

    pub(super) fn restart_vim(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.vim.message.clear();
        if self.has_vim(cx) {
            self.use_leader(cx);
            self.with_vim(window, cx, |engine, host| engine.reset(host));
        }
        self.show_vim(cx);
    }

    pub(super) fn use_leader(&mut self, cx: &gpui::App) {
        let leader = cx.global::<Keys>().keymap.leader.clone();
        self.vim.engine.set_leader(leader);
        let mappings = Arc::clone(&cx.global::<Keys>().mappings);
        self.vim.engine.set_mappings(mappings);
    }

    pub(super) fn show_vim(&self, cx: &mut Context<Self>) {
        let mode = if self.has_vim(cx) {
            self.vim.input_mode()
        } else {
            InputMode::Typing
        };
        if let Some(view) = self.view(cx) {
            view.update(cx, |view, cx| view.set_input_mode(mode, cx));
        }
    }

    pub(super) fn vim_follows_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_vim(cx) {
            self.with_vim(window, cx, |engine, host| {
                engine.follow_host_selection(host)
            });
        } else if let Some(view) = self.view(cx) {
            view.update(cx, |view, _| view.take_edits());
        }
    }

    pub(super) fn remember_place(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_this_place(cx);
        if self.has_vim(cx) {
            self.with_vim(window, cx, |engine, host| engine.remember_place(host));
        }
    }

    pub(super) fn type_over(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.with_vim(window, cx, |engine, host| engine.type_over(host, text));
        cx.notify();
    }

    pub(super) fn leave_footnote_in_vim(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.has_vim(cx) || !self.vim.engine.is_idle() {
            return false;
        }
        let view = self.view(cx);
        let is_left = view
            .is_some_and(|view| view.update(cx, |view, cx| view.return_from_footnote(window, cx)));
        if is_left {
            self.vim.message.clear();
            self.vim_follows_text(window, cx);
        }
        is_left
    }

    pub(super) fn feed_vim(
        &mut self,
        press: &KeyPress,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let is_composing = self
            .view(cx)
            .is_none_or(|view| view.read(cx).page().composed_text().is_some());
        if is_composing || !self.has_vim(cx) {
            return false;
        }
        self.vim.message.clear();
        let is_taken = self.with_vim(window, cx, |engine, host| engine.press(host, press));
        self.wait_for_next_key(window, cx);
        cx.notify();
        is_taken.unwrap_or(false)
    }

    fn wait_for_next_key(&mut self, window: &Window, cx: &Context<Self>) {
        self.vim.waiting = self.vim.engine.is_waiting_for_time().then(|| {
            cx.spawn_in(window, async move |main, cx| {
                cx.background_executor().timer(TIME_FOR_NEXT_KEY).await;
                let _ = main.update_in(cx, |main, window, cx| {
                    main.with_vim(window, cx, |engine, host| engine.time_is_up(host));
                    cx.notify();
                });
            })
        });
    }

    fn with_vim<R>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        act: impl FnOnce(&mut Engine, &mut dyn Host) -> R,
    ) -> Option<R> {
        let view = self.view(cx)?;
        let document = view.read(cx).page().document().id();
        let edits = view.update(cx, |view, _| view.take_edits());
        let mut engine = std::mem::take(&mut self.vim.engine);
        engine.show_document(document);
        for edit in edits {
            engine.follow_edit(&edit);
        }
        let mut lent = Lent {
            main: self,
            view,
            window,
            cx,
            joined: None,
        };
        let result = act(&mut engine, &mut lent);
        let mut hints = engine.hints(&lent);
        lent.cx.global::<Keys>().name_own_commands(&mut hints);
        if engine.has_new_fragments() {
            let held = pictures_in(engine.held_fragments());
            self.carry_pictures(&held, cx);
        }
        self.vim.engine = engine;
        self.follow_key_hints(hints, window, cx);
        self.show_vim(cx);
        Some(result)
    }
}

struct Lent<'a, 'c> {
    main: &'a mut MainWindow,
    view: Entity<EditorView>,
    window: &'a mut Window,
    cx: &'a mut Context<'c, MainWindow>,
    joined: Option<Entity<EditorView>>,
}

impl Lent<'_, '_> {
    fn page(&self) -> &Page {
        self.view.read(self.cx).page()
    }

    fn with_page<R>(&mut self, act: impl FnOnce(&mut Page) -> R) -> R {
        self.view.update(self.cx, |view, cx| view.step(cx, act))
    }

    fn apply(
        &mut self,
        change: impl FnOnce(&mut Page) -> Result<(), crate::editor::Refusal>,
    ) -> Option<Arc<Transaction>> {
        let window = &mut *self.window;
        self.view.update(self.cx, |view, cx| {
            view.apply_for_engine(window, cx, change)
        })
    }

    fn switch_of(name: &str) -> Option<Switch> {
        match name {
            "number" => Some(Switch::LineNumbers),
            "relativenumber" => Some(Switch::RelativeLineNumbers),
            "displaylines" => Some(Switch::VimDisplayLines),
            _ => None,
        }
    }

    fn turn(&mut self, switch: Switch, is_on: bool) {
        if let Some(settings) = self.main.project().read(self.cx).settings() {
            settings.turn(switch, is_on);
        }
    }
}

impl Host for Lent<'_, '_> {
    fn document(&self) -> Document {
        self.page().document().clone()
    }

    fn selection(&self) -> Selection {
        self.page().selection()
    }

    fn set_selection(&mut self, selection: Selection) {
        let window = &mut *self.window;
        self.view.update(self.cx, |view, cx| {
            view.with_page(window, cx, |page| page.select(selection));
        });
    }

    fn display_line_at(&mut self, position: Position) -> CharRange {
        let line = self.with_page(|page| page.layout_mut().line_of(position));
        line.map_or(CharRange::default(), |(start, end)| CharRange {
            start: start.offset,
            end: end.offset,
        })
    }

    fn display_line_move(&mut self, from: Position, lines: i32) -> Position {
        self.with_page(|page| page.lines_away(from, lines))
    }

    fn column_move(&mut self, from: Position, columns: i32) -> Position {
        self.with_page(|page| page.columns_away(from, columns))
    }

    fn scroll_half_page(
        &mut self,
        from: Position,
        direction: Direction,
        lines: Option<u32>,
    ) -> Position {
        let down = direction == Direction::Forward;
        self.with_page(|page| page.half_a_view_away(from, down, lines))
    }

    fn scroll_line_to(&mut self, place: ScreenPlace) {
        self.with_page(|page| page.scroll_line_to(place));
    }

    fn screen_line(&mut self, place: ScreenPlace, lines: u32) -> Position {
        let shown = self.page().lines_in_reach();
        let Some(last) = shown.len().checked_sub(1) else {
            return self.selection().caret;
        };
        let away = (lines as usize).min(last);
        match place {
            ScreenPlace::Top => shown[away],
            ScreenPlace::Middle => shown[last / 2],
            ScreenPlace::Bottom => shown[last - away],
        }
    }

    fn commit(&mut self, transaction: Transaction) -> Option<Arc<Transaction>> {
        let edit = self.apply(|page| page.commit_as_given(transaction))?;
        self.main.bring_pictures(&edit, self.cx);
        Some(edit)
    }

    fn write(&mut self, text: &str) -> Option<Arc<Transaction>> {
        self.apply(|page| page.write(None, text))
    }

    fn follow_typed(&mut self, text: &str) -> Option<Arc<Transaction>> {
        self.apply(|page| page.follow_typed(text))
    }

    fn leaves_signs(&self) -> bool {
        self.page().leaves_signs()
    }

    fn undo(&mut self) -> Option<Arc<Transaction>> {
        self.apply(|page| page.run(EditorCommand::Undo))
    }

    fn redo(&mut self) -> Option<Arc<Transaction>> {
        self.apply(|page| page.run(EditorCommand::Redo))
    }

    fn begin_undo_step(&mut self) {
        self.page().begin_undo_step();
        self.joined = Some(self.view.clone());
    }

    fn end_undo_step(&mut self) {
        if let Some(view) = self.joined.take() {
            view.read(self.cx).page().end_undo_step();
        }
    }

    fn show_copied(&mut self, copied: Selection) {
        self.view
            .update(self.cx, |view, cx| view.show_copied(copied, cx));
    }

    fn write_clipboard(&mut self, fragment: &Document) {
        self.view.update(self.cx, |view, cx| {
            view.put_on_clipboard(fragment, cx);
        });
    }

    fn read_clipboard(&mut self) -> Option<Document> {
        let contents = clipboard(self.cx)?.read(self.cx);
        let (fragment, assets) = read_fragment(&contents, &Cancel::default())?;
        self.main.hold_pictures(assets);
        Some(fragment)
    }

    fn open_search(&mut self, direction: Direction) {
        self.main
            .open_jump(is_backward(direction), self.window, self.cx);
    }

    fn repeat_search(&mut self, from: Position, reversed: bool, count: u32) -> Option<Position> {
        let found = self.main.match_from(from, reversed, count, self.cx);
        found.map_err(|message| self.main.vim.say(message)).ok()
    }

    fn last_search(&self) -> SearchQuery {
        self.main.search.query()
    }

    fn search_options(&self) -> Options {
        self.main.search.chosen_options()
    }

    fn set_last_search(&mut self, query: SearchQuery, direction: Direction) {
        let backward = is_backward(direction);
        self.main.search_once(query, backward, self.window, self.cx);
    }

    fn clear_search_highlight(&mut self) {
        self.main.clear_highlight(self.cx);
    }

    fn unknown_word_from(
        &self,
        from: Position,
        direction: Direction,
        count: u32,
    ) -> Option<Position> {
        let view = self.view.read(self.cx);
        view.unknown_word_from(from, direction == Direction::Forward, count)
    }

    fn run_command(&mut self, id: &str) -> bool {
        let command = Command::find(id).or_else(|| LocalCommand::find(id));
        if let Some(command) = command {
            if self.main.can_run(command, self.cx) {
                self.main.run_command(command, self.window, self.cx);
            }
        } else if self.cx.global::<Keys>().title_of(id).is_some() {
            self.main.run_own(id, self.window, self.cx);
        } else {
            return false;
        }
        self.view = self.main.view(self.cx).unwrap_or_else(|| self.view.clone());
        true
    }

    fn show_message(&mut self, message: &str) {
        message.clone_into(&mut self.main.vim.message);
    }

    fn heading_level(&self, style: StyleRef) -> u8 {
        self.page().styles().built_in_base(style).heading_level()
    }

    fn styled_indent(&self, style: StyleRef) -> f64 {
        self.page().styles().paragraph(style).indent_start
    }

    fn is_followed_by_body(&self, style: StyleRef) -> bool {
        self.page().styles().is_followed_by_body(style)
    }

    fn is_split(&self) -> bool {
        self.main.is_divided(self.cx)
    }

    fn leave_place(&mut self, from: Position) {
        let document = self.page().document().id();
        self.main.trail.leave(Stop {
            document,
            position: from,
        });
    }

    fn step_through_places(&mut self, direction: Direction, count: u32) -> Passage {
        let document = self.page().document().id();
        match self.main.next_place(direction, count, self.cx) {
            None => Passage::Nowhere,
            Some(stop) if stop.document == document => Passage::Here(stop.position),
            Some(stop) => {
                self.main.go_to_stop(stop, self.window, self.cx);
                Passage::Elsewhere
            }
        }
    }

    fn open_link(&mut self) -> bool {
        let known = OPEN_LINK.iter().filter_map(|id| Command::find(id));
        let mut possible = known.filter(|command| self.main.can_run(command, self.cx));
        let Some(command) = possible.next() else {
            return false;
        };
        self.run_command(command.id)
    }

    fn open_chapter(&mut self, name: &str) -> bool {
        let project = self.main.project().clone();
        let Some(chapter) = project.read(self.cx).chapter_named(name) else {
            return false;
        };
        let window = &mut *self.window;
        project.update(self.cx, |project, cx| {
            project.open_chapter(&chapter, window, cx);
        });
        true
    }

    fn option(&self, name: &str) -> Option<bool> {
        if name == "ignorecase" {
            return Some(!self.main.search.chosen_options().match_case);
        }
        let switch = Self::switch_of(name)?;
        Some(self.main.is_shown(switch, self.cx))
    }

    fn set_option(&mut self, name: &str, enabled: bool) {
        if name == "ignorecase" {
            let set = |options: &mut Options| options.match_case = !enabled;
            self.main.set_search_option(set, self.window, self.cx);
            return;
        }
        let Some(switch) = Self::switch_of(name) else {
            return;
        };
        self.turn(switch, enabled);
        if switch == Switch::RelativeLineNumbers && enabled {
            self.turn(Switch::LineNumbers, true);
        }
        self.main.wear_settings(self.cx);
    }
}
