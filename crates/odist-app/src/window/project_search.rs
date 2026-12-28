use super::dialogs::field;
use super::toolbar::frame;
use crate::commands::{Run, bindings_in};
use crate::files::{Project, SearchedChapters};
use crate::theme::{Theme, font_size, small_font_size};
use crate::theme::{px, row_height, space};
use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    HighlightStyle, InteractiveElement, IntoElement, KeyBinding, ParentElement, Render, Result,
    Role, ScrollStrategy, SharedString, StatefulInteractiveElement, Styled, StyledText,
    Subscription, Task, Toggled, UniformListScrollHandle, Window, actions, div,
    prelude::FluentBuilder, uniform_list,
};
use gpui_component::FocusTrapElement;
use gpui_component::input::{Input, InputEvent, InputState};
use odist_commands::{LocalCommand, Place, System};
use odist_core::{Document, ResolvedStyles, Selection, wanted_tags};
use odist_search::{Excerpt, Excerpts, Options, Pattern, SearchError};
use odist_vim::SearchQuery;
use odist_workspace::{Cancel, ProjectPath};
use std::sync::Arc;

actions!(project_search, [Next, Previous]);

const CONTEXT: &str = "OdistProjectSearch";
const TITLE: &str = "Find in all chapters";
const WIDTH: f32 = 720.0;
const TOP: f32 = 56.0;
const ROW: f32 = 30.0;
const MOST_ROWS: usize = 16;
const MOST_SHOWN: usize = 2000;

const MATCH_CASE: &str = "editor.find.matchCase";
const WHOLE_WORD: &str = "editor.find.wholeWord";
const EXPRESSION: &str = "editor.find.expression";
const CLOSE: &str = "editor.find.close";

pub fn bind_keys(cx: &mut App) -> Result<()> {
    let bindings = bindings_in(Place::FindBar, CONTEXT, cx)?;
    cx.bind_keys(bindings);
    cx.bind_keys([
        KeyBinding::new("down", Next, Some(CONTEXT)),
        KeyBinding::new("up", Previous, Some(CONTEXT)),
    ]);
    Ok(())
}

pub enum ProjectSearchEvent {
    Chosen {
        chapter: ProjectPath,
        selection: Selection,
        query: SearchQuery,
    },
    Dismissed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Row {
    Chapter(usize),
    Match(usize, usize),
}

struct FoundInChapter {
    chapter: ProjectPath,
    excerpts: Excerpts,
}

struct Searching {
    cancel: Cancel,
    _work: Task<()>,
}

impl Drop for Searching {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

type Documents = Arc<[(ProjectPath, Document)]>;

pub struct ProjectSearch {
    query: Entity<InputState>,
    options: Options,
    tags_in: Option<Arc<ResolvedStyles>>,
    documents: Option<Documents>,
    unread: usize,
    found: Vec<FoundInChapter>,
    rows: Vec<Row>,
    selected: usize,
    error: Option<SearchError>,
    searching: Option<Searching>,
    goes_when_found: bool,
    scroll: UniformListScrollHandle,
    container: FocusHandle,
    _reading: Task<()>,
    _typing: Subscription,
}

impl EventEmitter<ProjectSearchEvent> for ProjectSearch {}

impl ProjectSearch {
    pub fn new(
        project: &Entity<Project>,
        query: SearchQuery,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let SearchQuery { pattern, options } = query;
        let query = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(TITLE)
                .default_value(pattern)
        });
        query.update(cx, |query, cx| query.select_all(window, cx));
        let typing = cx.subscribe(&query, |panel, _, event: &InputEvent, cx| match event {
            InputEvent::PressEnter { .. } => panel.go(cx),
            InputEvent::Change => panel.search(cx),
            _ => {}
        });
        let shown = project.read(cx);
        let tags_in = shown.has_tags().then(|| Arc::clone(shown.shared_styles()));
        let reading = shown.documents_to_search(cx);
        let reading = cx.spawn(async move |panel, cx| {
            let SearchedChapters { documents, unread } = reading.await;
            let _ = panel.update(cx, |panel, cx| {
                panel.documents = Some(documents.into());
                panel.unread = unread;
                panel.search(cx);
            });
        });
        Self {
            query,
            options,
            tags_in,
            documents: None,
            unread: 0,
            found: Vec::new(),
            rows: Vec::new(),
            selected: 0,
            error: None,
            searching: None,
            goes_when_found: false,
            scroll: UniformListScrollHandle::new(),
            container: cx.focus_handle(),
            _reading: reading,
            _typing: typing,
        }
    }

    fn search(&mut self, cx: &mut Context<Self>) {
        self.searching = None;
        self.goes_when_found = false;
        self.error = None;
        cx.notify();
        let source = self.query.read(cx).value();
        if source.is_empty() {
            return self.show(Vec::new(), cx);
        }
        let pattern = match Pattern::compile(&source, self.options) {
            Ok(pattern) => pattern,
            Err(error) => {
                self.error = Some(error);
                return self.show(Vec::new(), cx);
            }
        };
        let Some(documents) = self.documents.clone() else {
            return;
        };
        let is_written_out = self.options != Options::default();
        let tags_in = self.tags_in.clone().filter(|_| !is_written_out);
        let tags = tags_in.zip(wanted_tags(&source));
        let cancel = Cancel::default();
        let seeking = cx.background_spawn({
            let cancel = cancel.clone();
            async move {
                let tagged = tags
                    .map(|(styles, wanted)| find_tagged_in(&documents, &styles, &wanted, &cancel));
                match tagged {
                    Some(tagged) if !tagged.is_empty() => Ok(tagged),
                    _ => find_in(&documents, &pattern, &cancel),
                }
            }
        });
        let work = cx.spawn(async move |panel, cx| {
            let found = seeking.await;
            let _ = panel.update(cx, |panel, cx| {
                panel.searching = None;
                match found {
                    Ok(found) => panel.show(found, cx),
                    Err(error) => {
                        panel.error = Some(error);
                        panel.show(Vec::new(), cx);
                    }
                }
                if std::mem::take(&mut panel.goes_when_found) {
                    panel.go(cx);
                }
            });
        });
        self.searching = Some(Searching {
            cancel,
            _work: work,
        });
    }

    fn show(&mut self, found: Vec<FoundInChapter>, cx: &mut Context<Self>) {
        self.rows.clear();
        for (place, chapter) in found.iter().enumerate() {
            self.rows.push(Row::Chapter(place));
            let matches = 0..chapter.excerpts.shown.len();
            self.rows
                .extend(matches.map(|index| Row::Match(place, index)));
        }
        self.found = found;
        self.selected = 1;
        self.scroll.scroll_to_item(0, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn step(&mut self, forward: bool, cx: &mut Context<Self>) {
        let is_match = |place: &usize| matches!(self.rows.get(*place), Some(Row::Match(..)));
        let next = if forward {
            (self.selected + 1..self.rows.len()).find(is_match)
        } else {
            (0..self.selected).rev().find(is_match)
        };
        if let Some(next) = next {
            self.selected = next;
            let shown = if next == 1 { 0 } else { next };
            self.scroll.scroll_to_item(shown, ScrollStrategy::Nearest);
            cx.notify();
        }
    }

    fn excerpt(&self, chapter: usize, index: usize) -> Option<(&ProjectPath, &Excerpt)> {
        let found = self.found.get(chapter)?;
        Some((&found.chapter, found.excerpts.shown.get(index)?))
    }

    fn go(&mut self, cx: &mut Context<Self>) {
        let is_waiting = self.searching.is_some() || self.documents.is_none();
        if is_waiting {
            self.goes_when_found = true;
        } else {
            self.choose(self.selected, cx);
        }
    }

    fn choose(&self, place: usize, cx: &mut Context<Self>) {
        let Some(Row::Match(chapter, index)) = self.rows.get(place).copied() else {
            return;
        };
        let Some((chapter, excerpt)) = self.excerpt(chapter, index) else {
            return;
        };
        cx.emit(ProjectSearchEvent::Chosen {
            chapter: chapter.clone(),
            selection: excerpt.selection(),
            query: SearchQuery {
                pattern: self.query.read(cx).value().to_string(),
                options: self.options,
            },
        });
    }

    fn status(&self, cx: &App) -> String {
        if let Some(error) = self.error {
            return error.to_string();
        }
        let is_waiting = self.searching.is_some() || self.documents.is_none();
        if self.query.read(cx).value().is_empty() || is_waiting && self.found.is_empty() {
            return String::new();
        }
        let count: usize = self.found.iter().map(|found| found.excerpts.count).sum();
        let chapters = match self.found.len() {
            1 => "1 chapter".to_owned(),
            several => format!("{several} chapters"),
        };
        let found = if count == 0 {
            "No results".to_owned()
        } else {
            format!("{count} in {chapters}")
        };
        match self.unread {
            0 => found,
            1 => format!("{found}, 1 chapter unreadable"),
            unread => format!("{found}, {unread} chapters unreadable"),
        }
    }

    fn switch(&mut self, id: &str, cx: &mut Context<Self>) {
        let options = &mut self.options;
        let option = match id {
            MATCH_CASE => &mut options.match_case,
            WHOLE_WORD => &mut options.whole_word,
            EXPRESSION => &mut options.regular_expression,
            _ => return,
        };
        *option = !*option;
        self.search(cx);
    }

    fn option_button(
        &self,
        id: &'static str,
        face: &'static str,
        is_on: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let command = LocalCommand::find(id);
        let label = command.map_or(id, |command| command.title);
        let shortcuts = command.map(|command| command.default_shortcuts_on(System::CURRENT));
        let keys: Vec<String> = shortcuts
            .iter()
            .flatten()
            .map(ToString::to_string)
            .collect();
        let hint = format!("{label}  {}", keys.join(" "));
        frame(id, label.to_owned(), Some(hint), true, is_on, cx)
            .aria_toggled(Toggled::from(is_on))
            .child(div().px(px(8.0)).child(face))
            .on_click(cx.listener(move |panel, _, _, cx| panel.switch(id, cx)))
    }

    fn heading(&self, chapter: usize, cx: &App) -> Option<gpui::AnyElement> {
        let theme = Theme::of(cx);
        let found = self.found.get(chapter)?;
        let folder = found.chapter.folder().map(ToOwned::to_owned);
        let title: SharedString = found.chapter.title().to_owned().into();
        let quiet = |text: String| {
            div()
                .flex_none()
                .text_size(small_font_size())
                .text_color(theme.muted)
                .child(text)
        };
        let row = div()
            .h(px(row_height(ROW)))
            .w_full()
            .px(px(10.0))
            .flex()
            .items_center()
            .gap(space(8.0))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .children(folder.map(quiet))
            .child(div().flex_1())
            .child(quiet(found.excerpts.count.to_string()));
        Some(row.into_any_element())
    }

    fn row(&self, place: usize, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let (chapter, index) = match self.rows.get(place)? {
            Row::Chapter(chapter) => return self.heading(*chapter, cx),
            Row::Match(chapter, index) => (*chapter, *index),
        };
        let theme = Theme::of(cx);
        let (path, excerpt) = self.excerpt(chapter, index)?;
        let is_selected = place == self.selected;
        let bold = HighlightStyle {
            color: Some(theme.accent),
            font_weight: Some(FontWeight::BOLD),
            ..HighlightStyle::default()
        };
        let text =
            StyledText::new(excerpt.text.clone()).with_highlights([(excerpt.marked.clone(), bold)]);
        let row = div()
            .id(("found", place))
            .debug_selector(move || format!("found-{chapter}-{index}"))
            .role(Role::ListBoxOption)
            .aria_label(excerpt.text.clone())
            .aria_description(path.title().to_owned())
            .aria_selected(is_selected)
            .when(
                is_selected,
                StatefulInteractiveElement::aria_active_descendant,
            )
            .h(px(row_height(ROW)))
            .w_full()
            .pl(px(22.0))
            .pr(px(10.0))
            .flex()
            .items_center()
            .rounded(theme.radius)
            .map(|row| {
                if is_selected {
                    row.bg(theme.accent_soft)
                } else {
                    row.hover(|style| style.bg(theme.hover))
                }
            })
            .child(div().flex_1().min_w_0().truncate().child(text))
            .on_click(cx.listener(move |panel, _, _, cx| panel.choose(place, cx)));
        Some(row.into_any_element())
    }

    fn list(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let rows = cx.processor(|panel: &mut Self, range: std::ops::Range<usize>, _, cx| {
            let mut rows = Vec::new();
            for place in range {
                rows.extend(panel.row(place, cx));
            }
            rows
        });
        let shown = u16::try_from(self.rows.len().min(MOST_ROWS)).unwrap_or_default();
        div()
            .id("found-list")
            .role(Role::ListBox)
            .aria_label("Results")
            .h(px(row_height(ROW) * f32::from(shown)))
            .child(
                uniform_list("found-rows", self.rows.len(), rows)
                    .track_scroll(&self.scroll)
                    .size_full(),
            )
    }
}

fn find_tagged_in(
    documents: &[(ProjectPath, Document)],
    styles: &ResolvedStyles,
    wanted: &[String],
    cancel: &Cancel,
) -> Vec<FoundInChapter> {
    let mut found = Vec::new();
    let mut room = MOST_SHOWN;
    for (chapter, document) in documents {
        if cancel.is_cancelled() {
            break;
        }
        let excerpts = Excerpts::tagged(document, styles, wanted, room);
        room -= excerpts.shown.len();
        if excerpts.count > 0 {
            let chapter = chapter.clone();
            found.push(FoundInChapter { chapter, excerpts });
        }
    }
    found
}

fn find_in(
    documents: &[(ProjectPath, Document)],
    pattern: &Pattern,
    cancel: &Cancel,
) -> Result<Vec<FoundInChapter>, SearchError> {
    let mut found = Vec::new();
    let mut room = MOST_SHOWN;
    for (chapter, document) in documents {
        if cancel.is_cancelled() {
            break;
        }
        let excerpts = Excerpts::of(document, pattern.clone(), room)?;
        room -= excerpts.shown.len();
        if excerpts.count > 0 {
            let chapter = chapter.clone();
            found.push(FoundInChapter { chapter, excerpts });
        }
    }
    Ok(found)
}

impl Focusable for ProjectSearch {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.query.focus_handle(cx)
    }
}

impl Render for ProjectSearch {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let input = Input::new(&self.query).aria_label(TITLE);
        let has_failed = self.error.is_some();
        let status = self.status(cx);
        let selector = status.clone();
        let query = field(&self.query, input, window, cx)
            .when(has_failed, |field| field.border_color(theme.failed));
        let Options {
            match_case,
            whole_word,
            regular_expression,
        } = self.options;
        let top = div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(query)
            .child(self.option_button(MATCH_CASE, "Aa", match_case, cx))
            .child(self.option_button(WHOLE_WORD, "Word", whole_word, cx))
            .child(self.option_button(EXPRESSION, ".*", regular_expression, cx));
        let status = (!status.is_empty()).then(|| {
            div()
                .id("project-search-status")
                .debug_selector(move || format!("found-{selector}"))
                .role(Role::Status)
                .aria_label(status.clone())
                .px(px(10.0))
                .text_size(small_font_size())
                .text_color(if has_failed {
                    theme.failed
                } else {
                    theme.muted
                })
                .child(status)
        });
        let panel = div()
            .id("project-search")
            .debug_selector(|| "project-search".into())
            .role(Role::Dialog)
            .aria_label(TITLE)
            .key_context(CONTEXT)
            .on_action(cx.listener(|panel, _: &Next, _, cx| panel.step(true, cx)))
            .on_action(cx.listener(|panel, _: &Previous, _, cx| panel.step(false, cx)))
            .on_action(
                cx.listener(|panel, run: &Run, _, cx| match run.command.as_ref() {
                    CLOSE => cx.emit(ProjectSearchEvent::Dismissed),
                    id => panel.switch(id, cx),
                }),
            )
            .on_mouse_down_out(cx.listener(|_, _, _, cx| cx.emit(ProjectSearchEvent::Dismissed)))
            .occlude()
            .w(px(WIDTH))
            .max_w_full()
            .p(px(6.0))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .rounded(theme.popup_radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popup)
            .shadow_lg()
            .text_size(font_size())
            .text_color(theme.text)
            .child(top)
            .children(status)
            .when(!self.rows.is_empty(), |panel| panel.child(self.list(cx)))
            .focus_trap("project-search-focus", &self.container);
        div()
            .absolute()
            .top(px(TOP))
            .left_0()
            .right_0()
            .px(px(24.0))
            .flex()
            .justify_center()
            .child(panel)
    }
}
