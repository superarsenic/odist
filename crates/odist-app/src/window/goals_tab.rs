use super::fields::{NumberEdited, NumberField, NumberKind, labelled, section};
use super::word_count::{WordCount, words_towards};
use crate::editor::EditorView;
use crate::files::Project;
use crate::theme::{Theme, font_size, px, space};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, Role, StatefulInteractiveElement, Styled, Subscription, Window, div,
    relative,
};
use odist_core::edit::WordGoal;

const CHAPTER: &str = "chapter-";
const PROJECT: &str = "project-";
const NO_GOAL: &str = "None";
const COUNTING: &str = "Counting…";
const BAR_HEIGHT: f32 = 6.0;
const CHAPTER_GOAL: NumberKind = goal_in_steps(100.0);
const PROJECT_GOAL: NumberKind = goal_in_steps(1_000.0);

const fn goal_in_steps(step: f64) -> NumberKind {
    NumberKind {
        label: "Word goal",
        least: 0.0,
        most: WordGoal::MOST as f64,
        step,
        decimals: 0,
        unit: "",
    }
}

fn goal_of(number: f64) -> Option<WordGoal> {
    WordGoal::new(number as u32)
}

pub struct GoalsTab {
    project: Entity<Project>,
    words: Entity<WordCount>,
    view: Option<Entity<EditorView>>,
    chapter: Entity<NumberField>,
    whole: Entity<NumberField>,
    _changes: [Subscription; 4],
}

impl GoalsTab {
    pub fn new(
        project: Entity<Project>,
        words: Entity<WordCount>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut field = |kind, place| {
            cx.new(|cx| NumberField::count(kind, NO_GOAL, window, cx).in_place(place))
        };
        let chapter = field(CHAPTER_GOAL, CHAPTER);
        let whole = field(PROJECT_GOAL, PROJECT);
        let changes = [
            cx.subscribe_in(&chapter, window, |tab, _, edited, window, cx| {
                let edited: &NumberEdited = edited;
                tab.set_chapter_goal(edited.0, window, cx);
            }),
            cx.subscribe(&whole, |tab, _, edited: &NumberEdited, cx| {
                tab.set_project_goal(edited.0, cx);
            }),
            cx.observe(&words, |_, _, cx| cx.notify()),
            cx.observe_in(&project, window, |tab, _, window, cx| {
                tab.show_project_goal(window, cx);
                cx.notify();
            }),
        ];
        let tab = Self {
            project,
            words,
            view: None,
            chapter,
            whole,
            _changes: changes,
        };
        tab.show_project_goal(window, cx);
        tab
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        let field = if self.view.is_some() {
            &self.chapter
        } else {
            &self.whole
        };
        window.focus(&field.focus_handle(cx), cx);
    }

    pub fn focus_project(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.whole.focus_handle(cx), cx);
    }

    pub fn follow(
        &mut self,
        view: Option<Entity<EditorView>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let goal = Self::chapter_goal(view.as_ref(), cx);
        show_goal(&self.chapter, goal, true, window, cx);
        if self.view != view {
            self.view = view;
            cx.notify();
        }
    }

    pub fn accept_typed(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(typed) = self.chapter.read(cx).unaccepted(cx) {
            self.set_chapter_goal(typed, window, cx);
        }
        if let Some(typed) = self.whole.read(cx).unaccepted(cx) {
            self.set_project_goal(typed, cx);
        }
    }

    fn chapter_goal(view: Option<&Entity<EditorView>>, cx: &App) -> Option<WordGoal> {
        WordGoal::of(view?.read(cx).page().document())
    }

    fn show_project_goal(&self, window: &mut Window, cx: &mut Context<Self>) {
        let project = self.project.read(cx);
        let (goal, is_enabled) = (project.word_goal(), project.can_change_look());
        show_goal(&self.whole, goal, is_enabled, window, cx);
    }

    fn set_chapter_goal(&self, words: f64, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = &self.view {
            view.update(cx, |view, cx| {
                view.format(window, cx, |page| page.set_word_goal(goal_of(words)));
            });
        }
    }

    fn set_project_goal(&self, words: f64, cx: &mut Context<Self>) {
        self.project
            .update(cx, |project, cx| project.set_word_goal(goal_of(words), cx));
    }
}

fn show_goal(
    field: &Entity<NumberField>,
    goal: Option<WordGoal>,
    is_enabled: bool,
    window: &mut Window,
    cx: &mut Context<GoalsTab>,
) {
    let words = goal.map_or(0, WordGoal::words);
    field.update(cx, |field, cx| {
        field.show(words.into(), is_enabled, window, cx);
    });
}

fn progress(
    place: &'static str,
    words: Option<usize>,
    goal: Option<WordGoal>,
    cx: &App,
) -> AnyElement {
    let theme = Theme::of(cx);
    let text = words.map_or(COUNTING.to_owned(), |words| words_towards(words, goal));
    let selector = format!("{place}{text}");
    let bar = goal.zip(words).map(|(goal, words)| {
        let part = (words as f32 / goal.words() as f32).min(1.0);
        div()
            .id(place)
            .debug_selector(move || format!("{place}progress"))
            .role(Role::ProgressIndicator)
            .aria_label(text.clone())
            .h(px(BAR_HEIGHT))
            .w_full()
            .rounded(theme.radius)
            .bg(theme.pressed)
            .child(
                div()
                    .debug_selector(move || format!("{place}reached"))
                    .h_full()
                    .w(relative(part))
                    .rounded(theme.radius)
                    .bg(theme.accent),
            )
    });
    div()
        .flex()
        .flex_col()
        .gap(space(6.0))
        .child(
            div()
                .debug_selector(move || selector)
                .child(words.map_or(COUNTING.to_owned(), |words| words_towards(words, goal))),
        )
        .children(bar)
        .into_any_element()
}

impl Render for GoalsTab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut rows = Vec::new();
        if self.view.is_some() {
            let goal = Self::chapter_goal(self.view.as_ref(), cx);
            let words = self.words.read(cx).words();
            rows.push(section("Chapter", cx));
            rows.push(progress(CHAPTER, words, goal, cx));
            rows.push(labelled(CHAPTER_GOAL.label, self.chapter.clone(), cx));
        }
        let project = self.project.read(cx);
        let (goal, words) = (project.word_goal(), project.words());
        rows.push(section("Project", cx));
        rows.push(progress(PROJECT, words, goal, cx));
        rows.push(labelled(PROJECT_GOAL.label, self.whole.clone(), cx));
        div()
            .flex()
            .flex_col()
            .gap(space(6.0))
            .text_size(font_size())
            .children(rows)
    }
}
