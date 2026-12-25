use super::main_window::MainWindow;
use crate::editor::{EditorCommand, EditorView, InputMode, Page};
use crate::keys::{CommandHost, Keys};
use crate::platform::clipboard;
use gpui::{Context, Entity, Window};
use scribe_commands::{Command, KeyPress};
use scribe_core::{
    Document, DocumentParts, Id, Node, Position, Selection, StyleRef, Text, Transaction,
};
use scribe_interchange::to_plain_text;
use scribe_search::{CharRange, DocumentSearcher, Options, Pattern, SearchError};
use scribe_vim::{Direction, Engine, Host, Mode, ScreenPlace, SearchQuery};
use scribe_workspace::Switch;
use std::sync::Arc;

const FIND: &str = "editor.find";
const FIRST_PRINTED: char = ' ';
const CONTROL_NAMES_FROM: u32 = '@' as u32;

#[derive(Default)]
pub struct Vim {
    engine: Engine,
    message: String,
    query: SearchQuery,
    searches_backward: bool,
    options: Options,
    copied: Option<(String, Document)>,
}

pub struct VimStatus {
    pub mode: &'static str,
    pub is_typing: bool,
    pub text: String,
}

impl Vim {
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
            } else if self.message.is_empty() {
                self.pending_keys()
            } else {
                self.message.clone()
            },
        }
    }

    fn pending_keys(&self) -> String {
        let keys = self.engine.pending_keys();
        match keys.split_first() {
            Some((leader, rest)) if self.engine.is_in_leader_sequence() => {
                let name = if *leader == ' ' {
                    "Space".to_owned()
                } else {
                    leader.to_string()
                };
                format!("{name} {}", written(rest)).trim_end().to_owned()
            }
            _ => written(keys),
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
        if self.has_vim(cx) {
            self.with_vim(window, cx, |engine, host| engine.remember_place(host));
        }
    }

    pub(super) fn type_over(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.with_vim(window, cx, |engine, host| engine.type_over(host, text));
        cx.notify();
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
        cx.notify();
        is_taken.unwrap_or(false)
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
        };
        let result = act(&mut engine, &mut lent);
        let hints = engine.hints(&lent);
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

    fn found(
        &self,
        from: Position,
        backward: bool,
        count: u32,
    ) -> Result<Option<Position>, SearchError> {
        let query = &self.main.vim.query;
        let mut searcher = DocumentSearcher::default();
        searcher.set_pattern(Some(Pattern::compile(&query.pattern, query.options)?));
        searcher.update(self.page().document())?;
        let first = if backward {
            searcher.previous(&Selection::at(from))
        } else {
            let after = Position::new(from.node, from.offset.0 + 1);
            searcher.next(&Selection::at(after))
        };
        let Some(first) = first else {
            return Ok(None);
        };
        let all = searcher.count();
        let further = count.saturating_sub(1) as usize % all;
        let index = if backward {
            first.index + all - further
        } else {
            first.index + further
        };
        let found = searcher.match_at(index % all);
        Ok(found.map(|found| found.selection().anchor))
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
        self.apply(|page| page.commit_as_given(transaction))
    }

    fn undo(&mut self) -> Option<Arc<Transaction>> {
        self.apply(|page| page.run(EditorCommand::Undo))
    }

    fn redo(&mut self) -> Option<Arc<Transaction>> {
        self.apply(|page| page.run(EditorCommand::Redo))
    }

    fn write_clipboard(&mut self, fragment: &Document) {
        let mut text = to_plain_text(fragment);
        text.pop();
        if let Some(clipboard) = clipboard(self.cx) {
            clipboard.write_text(text.clone(), self.cx);
        }
        self.main.vim.copied = Some((text, fragment.clone()));
    }

    fn read_clipboard(&mut self) -> Option<Document> {
        let text = clipboard(self.cx)?.read_text(self.cx)?;
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let copied = self.main.vim.copied.as_ref();
        if let Some((_, fragment)) = copied.filter(|(copied, _)| *copied == text) {
            return Some(fragment.clone());
        }
        let text = text.strip_suffix('\n').unwrap_or(&text);
        if text.is_empty() {
            return None;
        }
        let paragraphs = text
            .split('\n')
            .map(|line| Node::paragraph(Text::plain(line)));
        let parts = DocumentParts::in_order(Id::generate(), paragraphs.collect());
        Document::from_parts(parts).ok()
    }

    fn open_search(&mut self, _: Direction) {
        self.run_command(FIND);
    }

    fn repeat_search(&mut self, from: Position, reversed: bool, count: u32) -> Option<Position> {
        let pattern = self.main.vim.query.pattern.clone();
        if pattern.is_empty() {
            self.show_message("No previous search");
            return None;
        }
        let backward = self.main.vim.searches_backward != reversed;
        match self.found(from, backward, count) {
            Ok(Some(place)) => return Some(place),
            Ok(None) => self.show_message(&format!("Not found: {pattern}")),
            Err(error) => self.show_message(&error.to_string()),
        }
        None
    }

    fn last_search(&self) -> SearchQuery {
        self.main.vim.query.clone()
    }

    fn search_options(&self) -> Options {
        self.main.vim.options
    }

    fn set_last_search(&mut self, query: SearchQuery, direction: Direction) {
        self.main.vim.query = query;
        self.main.vim.searches_backward = direction == Direction::Backward;
    }

    fn clear_search_highlight(&mut self) {}

    fn run_command(&mut self, id: &str) -> bool {
        let Some(command) = Command::find(id) else {
            return false;
        };
        if self.main.can_run(command, self.cx) {
            self.main.run_command(command, self.window, self.cx);
            self.view = self.main.view(self.cx).unwrap_or_else(|| self.view.clone());
        }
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
            return Some(!self.main.vim.options.match_case);
        }
        let switch = Self::switch_of(name)?;
        Some(self.main.is_shown(switch, self.cx))
    }

    fn set_option(&mut self, name: &str, enabled: bool) {
        if name == "ignorecase" {
            self.main.vim.options.match_case = !enabled;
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
