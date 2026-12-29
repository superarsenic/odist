use super::find_bar::Fields;
use super::main_window::{MainWindow, Question};
use super::project_search::{ProjectSearch, ProjectSearchEvent};
use crate::editor::EditorView;
use gpui::{App, AppContext, Context, Entity, EntityId, Task, Window};
use odist_core::edit::{self, TextReplacement};
use odist_core::{Position, Selection};
use odist_search::{DocumentSearcher, Match, Options, Pattern, SearchError};
use odist_vim::{Direction, SearchQuery};
use std::collections::VecDeque;
use std::sync::Arc;

const LONGEST_SEED: u32 = 200;
const NO_EARLIER_SEARCH: &str = "No previous search";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchCommand {
    Find,
    Replace,
    Next,
    Previous,
    SwitchMatchCase,
    SwitchWholeWord,
    SwitchExpression,
    ReplaceMatch,
    ReplaceAll,
    Close,
}

enum Wish {
    FromOrigin,
    Next,
    Previous,
    ReplaceMatch(String),
    ReplaceAll(String),
    FinishJump,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Searched {
    view: EntityId,
    revision: u64,
}

struct Jump {
    start: Selection,
    top: f64,
    pattern: String,
    options_for_once: Option<Options>,
    was_backward: bool,
}

#[derive(Default)]
pub struct Search {
    found: Arc<DocumentSearcher>,
    found_in: Option<Searched>,
    pattern: String,
    options: Options,
    chosen_options: Option<Options>,
    error: Option<SearchError>,
    is_replacement_wrong: bool,
    report: Option<(Searched, String)>,
    is_open: bool,
    is_replacing: bool,
    is_highlighted: bool,
    is_backward: bool,
    jump: Option<Jump>,
    origin: Option<Selection>,
    own_selection: Option<Selection>,
    wishes: VecDeque<Wish>,
    searching: Option<Task<()>>,
    pub(super) fields: Option<Fields>,
}

impl Search {
    pub fn is_open(&self) -> bool {
        self.is_open
    }

    pub fn is_replacing(&self) -> bool {
        self.is_replacing
    }

    pub fn chosen_options(&self) -> Options {
        self.chosen_options.unwrap_or(self.options)
    }

    pub fn count(&self) -> usize {
        self.found.count()
    }

    pub fn has_failed(&self) -> bool {
        self.error.is_some() || self.is_replacement_wrong
    }

    pub fn query(&self) -> SearchQuery {
        SearchQuery {
            pattern: self.pattern.clone(),
            options: self.options,
        }
    }

    fn shows_matches(&self) -> bool {
        self.is_open || self.is_highlighted
    }

    fn step_from(&self, from: Position, backward: bool, count: u32) -> Option<Match> {
        let all = self.found.count();
        let first = if backward {
            self.found.previous(&Selection::at(from))
        } else {
            let after = Position::new(from.node, from.offset.0 + 1);
            self.found.next(&Selection::at(after))
        }?;
        let further = count.saturating_sub(1) as usize % all;
        let index = if backward {
            first.index + all - further
        } else {
            first.index + further
        };
        self.found.match_at(index % all)
    }

    fn compile(&mut self) {
        self.error = None;
        self.is_replacement_wrong = false;
        self.report = None;
        self.found_in = None;
        self.searching = None;
        self.wishes.clear();
        let mut searcher = DocumentSearcher::default();
        if !self.pattern.is_empty() {
            match Pattern::compile(&self.pattern, self.options) {
                Ok(pattern) => searcher.set_pattern(Some(pattern)),
                Err(error) => self.error = Some(error),
            }
        }
        self.found = Arc::new(searcher);
    }
}

fn searched(view: &Entity<EditorView>, cx: &App) -> Searched {
    Searched {
        view: view.entity_id(),
        revision: view.read(cx).page().revision(),
    }
}

fn select(
    view: &Entity<EditorView>,
    selection: Selection,
    window: &mut Window,
    cx: &mut Context<MainWindow>,
) {
    view.update(cx, |view, cx| {
        view.with_page(window, cx, |page| page.select(selection));
    });
}

impl MainWindow {
    pub(super) fn run_search_command(
        &mut self,
        command: SearchCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match command {
            SearchCommand::Find => self.open_find_bar(false, window, cx),
            SearchCommand::Replace => self.open_find_bar(true, window, cx),
            SearchCommand::Next => self.wish(Wish::Next, window, cx),
            SearchCommand::Previous => self.wish(Wish::Previous, window, cx),
            SearchCommand::SwitchMatchCase => {
                let is_on = self.search.options.match_case;
                self.set_search_option(|options| options.match_case = !is_on, window, cx);
            }
            SearchCommand::SwitchWholeWord => {
                let is_on = self.search.options.whole_word;
                self.set_search_option(|options| options.whole_word = !is_on, window, cx);
            }
            SearchCommand::SwitchExpression => {
                let is_on = self.search.options.regular_expression;
                self.set_search_option(|options| options.regular_expression = !is_on, window, cx);
            }
            SearchCommand::ReplaceMatch => {
                let text = self.replacement(cx);
                self.wish(Wish::ReplaceMatch(text), window, cx);
            }
            SearchCommand::ReplaceAll => {
                let text = self.replacement(cx);
                self.wish(Wish::ReplaceAll(text), window, cx);
            }
            SearchCommand::Close => self.close_find_bar(window, cx),
        }
    }

    pub(super) fn can_search(&self, command: SearchCommand, cx: &App) -> bool {
        let search = &self.search;
        let has_text = self.view(cx).is_some() && !self.is_start_shown(cx);
        has_text
            && match command {
                SearchCommand::Find | SearchCommand::Replace => true,
                SearchCommand::Next | SearchCommand::Previous => !search.pattern.is_empty(),
                SearchCommand::ReplaceMatch | SearchCommand::ReplaceAll => {
                    search.is_open && search.is_replacing && !search.pattern.is_empty()
                }
                _ => search.is_open,
            }
    }

    pub(super) fn is_search_option_on(&self, command: SearchCommand) -> bool {
        let options = self.search.options;
        match command {
            SearchCommand::SwitchMatchCase => options.match_case,
            SearchCommand::SwitchWholeWord => options.whole_word,
            SearchCommand::SwitchExpression => options.regular_expression,
            _ => false,
        }
    }

    pub(super) fn set_pattern(
        &mut self,
        pattern: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if pattern != self.search.pattern {
            if let Some(chosen) = self.search.chosen_options.take() {
                self.search.options = chosen;
            }
            pattern.clone_into(&mut self.search.pattern);
            self.compile_search(window, cx);
        }
    }

    pub(super) fn set_search_option(
        &mut self,
        set: impl Fn(&mut Options),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(chosen) = &mut self.search.chosen_options {
            set(chosen);
        }
        let mut options = self.search.options;
        set(&mut options);
        if options != self.search.options {
            self.search.options = options;
            self.name_replacement(window, cx);
            self.compile_search(window, cx);
        }
    }

    pub(super) fn search_once(
        &mut self,
        query: SearchQuery,
        backward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let search = &mut self.search;
        search.chosen_options.get_or_insert(search.options);
        search.options = query.options;
        search.is_backward = backward;
        search.pattern = query.pattern;
        self.compile_search(window, cx);
    }

    fn compile_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.compile();
        if self.search.is_open {
            self.search.wishes.push_back(Wish::FromOrigin);
        }
        self.seek(window, cx);
    }

    fn wish(&mut self, wish: Wish, window: &mut Window, cx: &mut Context<Self>) {
        self.search.report = None;
        self.search.is_replacement_wrong = false;
        self.search.wishes.push_back(wish);
        self.seek(window, cx);
    }

    fn seek(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.view(cx) else {
            return;
        };
        self.show_matches(cx);
        cx.notify();
        let search = &mut self.search;
        if !search.shows_matches() && search.wishes.is_empty() {
            return;
        }
        let wanted = searched(&view, cx);
        let is_hopeless = search.error == Some(SearchError::InvalidPattern);
        if is_hopeless || search.found_in == Some(wanted) {
            self.grant_wishes(&view, window, cx);
            return;
        }
        if search.searching.is_some() {
            return;
        }
        let mut searcher = DocumentSearcher::clone(&search.found);
        let document = view.read(cx).page().document().clone();
        let seeking = cx.background_spawn(async move {
            let outcome = searcher.update(&document);
            (searcher, outcome.err())
        });
        search.searching = Some(cx.spawn_in(window, async move |main, cx| {
            let (searcher, error) = seeking.await;
            let _ = main.update_in(cx, |main, window, cx| {
                main.search.searching = None;
                main.take_results(searcher, error, wanted);
                main.seek(window, cx);
            });
        }));
    }

    fn take_results(
        &mut self,
        searcher: DocumentSearcher,
        error: Option<SearchError>,
        searched: Searched,
    ) {
        self.search.found = Arc::new(searcher);
        self.search.error = error;
        self.search.found_in = Some(searched);
    }

    pub(super) fn show_matches(&self, cx: &mut Context<Self>) {
        let is_shown = self.search.shows_matches();
        let found = is_shown.then(|| self.search.found.clone());
        let covered = self.height_of_find_bar(cx);
        if let Some(view) = self.view(cx) {
            view.update(cx, |view, cx| view.set_matches(found, covered, cx));
        }
    }

    fn grant_wishes(
        &mut self,
        view: &Entity<EditorView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let before = searched(view, cx);
        while let Some(wish) = self.search.wishes.pop_front() {
            self.grant(wish, view, window, cx);
            if searched(view, cx) != before {
                self.seek(window, cx);
                return;
            }
        }
    }

    fn grant(
        &mut self,
        wish: Wish,
        view: &Entity<EditorView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let selection = view.read(cx).page().selection();
        match wish {
            Wish::FromOrigin => self.select_from_origin(view, window, cx),
            Wish::Next | Wish::Previous => {
                let found = if matches!(wish, Wish::Next) {
                    self.search.found.next(&selection)
                } else {
                    self.search.found.previous(&selection)
                };
                self.select_match(found, view, window, cx);
                self.search.origin = Some(view.read(cx).page().selection());
            }
            Wish::ReplaceMatch(text) => {
                self.search.wishes.push_front(Wish::Next);
                let replaced = self.search.found.replacement_of_selected(&selection, &text);
                self.replace(replaced.map(Vec::from_iter), view, window, cx);
            }
            Wish::ReplaceAll(text) => {
                let replaced = self.search.found.replacements(&text);
                let count = replaced.as_ref().map_or(0, Vec::len);
                if self.replace(replaced, view, window, cx) {
                    self.search.origin = Some(view.read(cx).page().selection());
                    self.search.report = Some((searched(view, cx), format!("{count} replaced")));
                }
            }
            Wish::FinishJump => self.finish_jump(view, window, cx),
        }
    }

    fn select_match(
        &mut self,
        found: Option<Match>,
        view: &Entity<EditorView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(found) = found {
            let selection = found.selection();
            self.search.own_selection = Some(selection);
            select(view, selection, window, cx);
        }
    }

    fn select_from_origin(
        &mut self,
        view: &Entity<EditorView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let search = &self.search;
        let Some(origin) = search.origin.map(|origin| origin.anchor) else {
            return;
        };
        let found = if search.jump.is_some() {
            search.step_from(origin, search.is_backward, 1)
        } else {
            search.found.next(&Selection::at(origin))
        };
        self.select_match(found, view, window, cx);
    }

    fn replace(
        &mut self,
        replacements: Result<Vec<TextReplacement>, SearchError>,
        view: &Entity<EditorView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match replacements {
            Ok(replacements) if replacements.is_empty() => false,
            Ok(replacements) => {
                let page = view.read(cx).page();
                let edit = edit::replace_text(page.document(), page.selection(), &replacements);
                let before = page.revision();
                view.update(cx, |view, cx| view.commit(edit, window, cx));
                view.read(cx).page().revision() != before
            }
            Err(error) => {
                self.search.wishes.clear();
                if error == SearchError::InvalidReplacement {
                    self.search.is_replacement_wrong = true;
                } else {
                    self.search.error = Some(error);
                }
                false
            }
        }
    }

    fn current_match(&self, cx: &App) -> Option<Match> {
        let selection = self.view(cx)?.read(cx).page().selection();
        self.search.found.selected(&selection)
    }

    pub(super) fn search_status(&self, cx: &App) -> String {
        let search = &self.search;
        if search.is_replacement_wrong {
            return SearchError::InvalidReplacement.to_string();
        }
        if let Some(error) = search.error {
            return error.to_string();
        }
        let shown = self.view(cx).map(|view| searched(&view, cx));
        if let Some((when, report)) = &search.report
            && shown == Some(*when)
        {
            return report.clone();
        }
        let is_waiting = search.found_in.is_none();
        if search.pattern.is_empty() || is_waiting {
            return String::new();
        }
        let all = search.found.count();
        match self.current_match(cx) {
            _ if all == 0 => "No results".to_owned(),
            Some(found) => format!("{} of {all}", found.index + 1),
            None => format!("{all} found"),
        }
    }

    pub(super) fn search_follows_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.view(cx) else {
            return;
        };
        let selection = view.read(cx).page().selection();
        if self.search.own_selection != Some(selection) {
            self.search.own_selection = None;
            self.search.origin = Some(selection);
        }
        if self.search.shows_matches() {
            if self.search.found_in != Some(searched(&view, cx)) {
                self.seek(window, cx);
            }
            cx.notify();
        }
    }

    pub(super) fn search_follows_chapter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = self.view(cx);
        let search = &mut self.search;
        search.jump = None;
        search.report = None;
        search.searching = None;
        search.wishes.clear();
        search.found_in = None;
        search.own_selection = None;
        search.origin = view.map(|view| view.read(cx).page().selection());
        self.seek(window, cx);
    }

    fn open_find_bar(&mut self, replacing: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.search.jump = None;
        self.search.is_backward = false;
        self.search.is_highlighted = false;
        self.start_search(replacing, window, cx);
    }

    pub(super) fn open_jump(
        &mut self,
        backward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(view) = self.view(cx) else {
            return;
        };
        let page = view.read(cx).page();
        let search = &mut self.search;
        search.jump = Some(Jump {
            start: page.selection(),
            top: page.layout().top(),
            pattern: search.pattern.clone(),
            options_for_once: search.chosen_options.map(|_| search.options),
            was_backward: search.is_backward,
        });
        search.is_backward = backward;
        self.start_search(false, window, cx);
    }

    fn selected_seed(&self, cx: &App) -> Option<String> {
        let view = self.view(cx)?;
        let page = view.read(cx).page();
        let (start, end) = page.document().ordered(page.selection());
        let is_short = start.node == end.node && end.offset.0 - start.offset.0 <= LONGEST_SEED;
        if !is_short || start == end || self.search.options.regular_expression {
            return None;
        }
        let text = page.document().node(start.node)?.text()?;
        let rest = text.as_str().chars().skip(start.offset.0 as usize);
        Some(
            rest.take((end.offset.0 - start.offset.0) as usize)
                .collect(),
        )
    }

    pub(super) fn find_in_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_dialog() {
            return;
        }
        let mut query = self.search.query();
        query.options = self.search.chosen_options();
        if let Some(seed) = self.selected_seed(cx) {
            query.pattern = seed;
        }
        self.show_project_search(query, window, cx);
    }

    pub(super) fn find_tag(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_dialog() {
            let query = SearchQuery {
                pattern: format!("#{name}"),
                options: Options::default(),
            };
            self.show_project_search(query, window, cx);
        }
    }

    pub(super) fn find_word(&mut self, word: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_dialog() {
            let query = SearchQuery {
                pattern: word.to_owned(),
                options: Options {
                    match_case: true,
                    whole_word: true,
                    regular_expression: false,
                },
            };
            self.show_project_search(query, window, cx);
        }
    }

    fn show_project_search(
        &mut self,
        query: SearchQuery,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let project = self.project().clone();
        let panel = cx.new(|cx| ProjectSearch::new(&project, query, window, cx));
        let answer = cx.subscribe_in(&panel, window, |main, _, event, window, cx| {
            main.close_dialog(window, cx);
            if let ProjectSearchEvent::Chosen {
                chapter,
                selection,
                query,
            } = event
            {
                main.remember_place(window, cx);
                main.keep_query(query, window, cx);
                main.leave_start(window, cx);
                main.project().clone().update(cx, |project, cx| {
                    project.open_selection(chapter, *selection, window, cx);
                });
            }
        });
        self.ask(Question::Search(panel), answer, window, cx);
    }

    fn keep_query(&mut self, query: &SearchQuery, window: &mut Window, cx: &mut Context<Self>) {
        self.search.chosen_options = None;
        self.search.options = query.options;
        self.search.pattern.clone_from(&query.pattern);
        self.search.is_backward = false;
        self.search.compile();
        if self.search.is_open {
            self.write_pattern(query.pattern.clone(), window, cx);
        }
        self.seek(window, cx);
    }

    fn start_search(&mut self, replacing: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.view(cx) else {
            return;
        };
        self.search.is_open = true;
        self.search.is_replacing = replacing;
        self.search.report = None;
        let page = view.read(cx).page();
        let (start, end) = page.document().ordered(page.selection());
        self.search.origin = Some(Selection {
            anchor: start,
            caret: end,
        });
        if let Some(seed) = self.selected_seed(cx) {
            self.set_pattern(&seed, window, cx);
        }
        self.seek(window, cx);
        let pattern = self.search.pattern.clone();
        self.focus_pattern(pattern, window, cx);
    }

    pub(super) fn submit_search(
        &mut self,
        backward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if backward {
            self.wish(Wish::Previous, window, cx);
        } else if self.search.jump.is_none() {
            self.wish(Wish::Next, window, cx);
        } else {
            if self.search.pattern.is_empty() {
                self.restore_pattern_before_jump(window, cx);
            }
            self.vim.note_search(Some(&self.search.pattern));
            self.wish(Wish::FinishJump, window, cx);
        }
    }

    fn restore_pattern_before_jump(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(jump) = &self.search.jump else {
            return;
        };
        if jump.pattern == self.search.pattern {
            return;
        }
        let pattern = jump.pattern.clone();
        let options_for_once = jump.options_for_once;
        self.write_pattern(pattern.clone(), window, cx);
        match options_for_once {
            Some(options) => {
                let backward = self.search.is_backward;
                self.search_once(SearchQuery { pattern, options }, backward, window, cx);
            }
            None => self.set_pattern(&pattern, window, cx),
        }
    }

    fn finish_jump(
        &mut self,
        view: &Entity<EditorView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.current_match(cx).is_none() {
            self.select_from_origin(view, window, cx);
        }
        let found = self.current_match(cx);
        let jump = self.search.jump.take();
        if let Some(found) = found {
            let place = Selection::at(found.selection().anchor);
            select(view, place, window, cx);
        } else {
            if let Some(jump) = jump {
                Self::return_from(&jump, view, window, cx);
            }
            let message = match self.search.error {
                Some(error) => error.to_string(),
                None if self.search.pattern.is_empty() => NO_EARLIER_SEARCH.to_owned(),
                None => format!("Not found: {}", self.search.pattern),
            };
            self.vim.say(message);
        }
        self.search.is_highlighted = found.is_some();
        self.leave_find_bar(window, cx);
    }

    fn return_from(
        jump: &Jump,
        view: &Entity<EditorView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        view.update(cx, |view, cx| {
            let caret = jump.start.caret;
            let node = view.page().document().node(caret.node);
            if let Some(length) = node.map(|node| node.text_length()) {
                let caret = Position::new(caret.node, caret.offset.0.min(length));
                view.with_page(window, cx, |page| page.select(Selection::at(caret)));
            }
            view.scroll_to(jump.top, cx);
        });
    }

    fn close_find_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.search.is_open {
            return;
        }
        let view = self.view(cx);
        if self.search.jump.is_some() {
            self.search.is_open = false;
            self.vim.note_search(None);
            self.restore_pattern_before_jump(window, cx);
            self.search.wishes.clear();
            if let Some((jump, view)) = self.search.jump.take().zip(view) {
                self.search.is_backward = jump.was_backward;
                Self::return_from(&jump, &view, window, cx);
            }
        } else if let Some((found, view)) = self.current_match(cx).zip(view)
            && self.has_vim(cx)
        {
            select(&view, Selection::at(found.selection().anchor), window, cx);
        }
        self.leave_find_bar(window, cx);
    }

    fn leave_find_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.is_open = false;
        self.search.report = None;
        self.search.is_replacement_wrong = false;
        self.seek(window, cx);
        self.settle_focus(window, cx);
    }

    pub(super) fn clear_highlight(&mut self, cx: &mut Context<Self>) {
        self.search.is_highlighted = false;
        self.show_matches(cx);
    }

    pub(super) fn match_from(
        &mut self,
        from: Position,
        reversed: bool,
        count: u32,
        cx: &mut Context<Self>,
    ) -> Result<Position, String> {
        let view = self.view(cx).filter(|_| !self.search.pattern.is_empty());
        let view = view.ok_or(NO_EARLIER_SEARCH)?;
        let wanted = searched(&view, cx);
        if self.search.error.is_none() && self.search.found_in != Some(wanted) {
            let mut searcher = DocumentSearcher::clone(&self.search.found);
            let outcome = searcher.update(view.read(cx).page().document());
            self.search.searching = None;
            self.take_results(searcher, outcome.err(), wanted);
        }
        if let Some(error) = self.search.error {
            return Err(error.to_string());
        }
        self.search.is_highlighted = true;
        self.show_matches(cx);
        let backward = self.search.is_backward != reversed;
        let found = self.search.step_from(from, backward, count);
        found
            .map(|found| found.selection().anchor)
            .ok_or_else(|| format!("Not found: {}", self.search.pattern))
    }
}

pub fn is_backward(direction: Direction) -> bool {
    direction == Direction::Backward
}
