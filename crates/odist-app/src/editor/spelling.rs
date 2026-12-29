use super::view::EditorView;
use gpui::{App, AppContext, Context, Global, Task, Window};
use odist_core::{CharOffset, Id, Position};
use odist_spell::{Checker, UnknownWords, Wanted};
use std::ops::Range;
use std::time::Duration;

const PAUSE_BETWEEN_CHECKS: Duration = Duration::from_millis(200);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spelling(pub Option<Wanted>);

impl Global for Spelling {}

impl Spelling {
    pub fn of(cx: &App) -> Self {
        cx.try_global::<Self>().cloned().unwrap_or_default()
    }

    pub fn apply(self, cx: &mut App) {
        if Self::of(cx) != self {
            cx.set_global(self);
            cx.refresh_windows();
        }
    }
}

#[derive(Default)]
pub(super) struct Spelled {
    checker: Checker,
    unknown: UnknownWords,
    checked: Option<(u64, Wanted)>,
    checking: Option<Task<()>>,
    typed_to: Option<Position>,
}

impl EditorView {
    pub(super) fn follow_spelling(&mut self, window: &Window, cx: &mut Context<Self>) {
        let caret = self.page.selection().caret;
        if !self.focus.is_focused(window) || self.spelled.typed_to != Some(caret) {
            self.spelled.typed_to = None;
        }
        self.check_spelling(cx);
    }

    pub(super) fn typed_at_caret(&mut self) {
        self.spelled.typed_to = Some(self.page.selection().caret);
    }

    fn check_spelling(&mut self, cx: &mut Context<Self>) {
        let Spelling(Some(wanted)) = Spelling::of(cx) else {
            if self.spelled.checked.is_some() {
                self.spelled = Spelled::default();
            }
            return;
        };
        let wanted = (self.page.revision(), wanted);
        if self.spelled.checking.is_some() || self.spelled.checked.as_ref() == Some(&wanted) {
            return;
        }
        let document = self.page.document().clone();
        let mut checker = std::mem::take(&mut self.spelled.checker);
        self.spelled.checking = Some(cx.spawn(async move |view, cx| {
            let checking = cx.background_spawn(async move {
                let unknown = checker.check(&document, &wanted.1);
                (checker, unknown, wanted)
            });
            let (checker, unknown, checked) = checking.await;
            let _ = view.update(cx, |view, cx| {
                view.spelled.checker = checker;
                view.spelled.unknown = unknown;
                view.spelled.checked = Some(checked);
                cx.notify();
            });
            cx.background_executor().timer(PAUSE_BETWEEN_CHECKS).await;
            let _ = view.update(cx, |view, cx| {
                view.spelled.checking = None;
                view.check_spelling(cx);
            });
        }));
    }

    pub fn unknown_words_in(&self, node: Id) -> Vec<Range<CharOffset>> {
        let Some(shown) = self.page.document().node(node) else {
            return Vec::new();
        };
        let is_being_typed = |range: &Range<CharOffset>| {
            let end = Position {
                node,
                offset: range.end,
            };
            self.spelled.typed_to == Some(end)
        };
        let mut ranges = self.spelled.unknown.in_node(shown);
        ranges.retain(|range| !is_being_typed(range));
        ranges
    }
}
