use super::fields::{NumberEdited, NumberField, NumberKind, Shown, labelled};
use super::panel_actions::{
    Action, CommandAsked, action, action_button, command_switch, in_two_columns,
};
use crate::editor::{ContentsValues, EditorView};
use crate::theme::{font_size, space};
use gpui::{
    App, AppContext, Context, Entity, EventEmitter, Focusable, IntoElement, ParentElement, Render,
    Styled, Subscription, Window, div,
};
use odist_core::MAX_HEADING_LEVEL;
use odist_core::edit::ContentsSetting;

const PLACE: &str = "contents-";
const LEVELS: NumberKind = NumberKind {
    label: "Heading levels",
    least: 1.0,
    most: MAX_HEADING_LEVEL as f64,
    step: 1.0,
    decimals: 0,
    unit: "",
};
const ACTIONS: [Action; 2] = [
    action("editor.contents.open", "Go to heading…"),
    action("editor.styles.edit", "Edit styles…"),
];

pub struct ContentsTab {
    view: Option<Entity<EditorView>>,
    values: Option<ContentsValues>,
    levels: Entity<NumberField>,
    _choosing: Subscription,
}

impl EventEmitter<CommandAsked> for ContentsTab {}

impl ContentsTab {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let levels =
            cx.new(|cx| NumberField::new(LEVELS, LEVELS.least, window, cx).in_place(PLACE));
        let choosing = cx.subscribe_in(
            &levels,
            window,
            |tab, _, edited: &NumberEdited, window, cx| tab.choose_levels(edited.0, window, cx),
        );
        Self {
            view: None,
            values: None,
            levels,
            _choosing: choosing,
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.levels.focus_handle(cx), cx);
    }

    pub fn follow(
        &mut self,
        view: Option<Entity<EditorView>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let page = view.as_ref().map(|view| view.read(cx).page());
        let values = page.and_then(|page| page.contents_values());
        if self.view == view && self.values == values {
            return;
        }
        if let Some(values) = values {
            let shown = Shown::number(f64::from(values.levels));
            self.levels.update(cx, |levels, cx| {
                levels.show_as(LEVELS, shown, true, window, cx);
            });
        }
        self.view = view;
        self.values = values;
        cx.notify();
    }

    pub fn accept_typed(&self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.levels.read(cx).unaccepted(cx);
        if let Some(typed) = typed.filter(|_| self.values.is_some()) {
            self.choose_levels(typed, window, cx);
        }
    }

    fn choose_levels(&self, levels: f64, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = &self.view {
            let setting = ContentsSetting::Levels(levels as u8);
            view.update(cx, |view, cx| {
                view.format(window, cx, |page| page.set_contents(setting));
            });
        }
    }
}

impl Render for ContentsTab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut rows = Vec::new();
        if let Some(values) = self.values {
            rows.push(command_switch(
                "Whole project",
                values.of_project,
                "editor.contents.project",
                cx,
            ));
            if values.of_project {
                rows.push(command_switch(
                    "Chapter titles",
                    values.chapter_titles,
                    "editor.contents.chapterTitles",
                    cx,
                ));
            }
            rows.push(command_switch(
                "Page numbers",
                values.page_numbers,
                "editor.contents.pageNumbers",
                cx,
            ));
            rows.push(labelled(LEVELS.label, self.levels.clone(), cx));
            let actions = ACTIONS.iter();
            let actions = actions.filter_map(|action| action_button(*action, true, None, cx));
            rows.push(in_two_columns(actions.collect()));
        }
        div()
            .flex()
            .flex_col()
            .gap(space(6.0))
            .text_size(font_size())
            .children(rows)
    }
}
