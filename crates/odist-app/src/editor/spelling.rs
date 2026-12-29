use super::of_window::OfWindow;
use super::view::EditorView;
use gpui::{App, AppContext, Context, Global, Task, Window};
use odist_core::edit::{self, TextReplacement};
use odist_core::{CharOffset, Id, Position, Selection};
use odist_spell::{Checker, Speller, UnknownWords, Wanted};
use std::ops::Range;
use std::time::Duration;

const PAUSE_BETWEEN_CHECKS: Duration = Duration::from_millis(200);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spelling(pub Option<Wanted>);

impl Global for Spelling {}

impl OfWindow for Spelling {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownWord {
    pub node: Id,
    pub range: Range<CharOffset>,
    pub text: String,
}

impl UnknownWord {
    fn selection(&self) -> Selection {
        let at = |offset| Position {
            node: self.node,
            offset,
        };
        Selection {
            anchor: at(self.range.start),
            caret: at(self.range.end),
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
        let Spelling(Some(wanted)) = self.worn::<Spelling>(cx) else {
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

    fn found_in(&self, node: Id) -> Vec<Range<CharOffset>> {
        let shown = self.page.document().node(node);
        shown.map_or_else(Vec::new, |node| self.spelled.unknown.in_node(node))
    }

    fn unknown_word(&self, node: Id, range: Range<CharOffset>) -> Option<UnknownWord> {
        let text = self.page.document().node(node)?.text()?;
        let text = text.slice(range.start, range.end)?.as_str().to_owned();
        Some(UnknownWord { node, range, text })
    }

    pub fn unknown_word_at_caret(&self) -> Option<UnknownWord> {
        let (start, end) = self.page.document().ordered(self.page.selection());
        let holds = |range: &Range<CharOffset>| {
            start.node == end.node && range.start <= start.offset && end.offset <= range.end
        };
        let range = self.found_in(start.node).into_iter().find(holds)?;
        self.unknown_word(start.node, range)
    }

    fn next_unknown_word(&self) -> Option<UnknownWord> {
        let caret = self.page.selection().caret;
        let document = self.page.document();
        let blocks: Vec<Id> = document.blocks().map(|block| block.id).collect();
        let here = blocks.iter().position(|id| *id == caret.node).unwrap_or(0);
        let (before, from_here) = blocks.split_at(here);
        let round = from_here.iter().chain(before).chain(blocks.get(here));
        round.enumerate().find_map(|(step, node)| {
            let ranges = self.found_in(*node).into_iter();
            let is_wanted = |range: &Range<CharOffset>| step > 0 || range.start >= caret.offset;
            self.unknown_word(*node, ranges.into_iter().find(is_wanted)?)
        })
    }

    pub fn unknown_word_from(&self, from: Position, forward: bool, count: u32) -> Option<Position> {
        let blocks = self.page.document().blocks();
        let mut places = Vec::new();
        let mut before = 0;
        let mut is_before = true;
        for block in blocks {
            let is_here = block.id == from.node;
            is_before &= !is_here;
            for range in self.found_in(block.id) {
                let is_passed = if forward {
                    range.start <= from.offset
                } else {
                    range.start < from.offset
                };
                before += usize::from(is_before || (is_here && is_passed));
                places.push(Position {
                    node: block.id,
                    offset: range.start,
                });
            }
        }
        let steps = usize::try_from(count.max(1)).ok()?;
        let length = places.len();
        let wanted = if forward {
            before + (steps - 1)
        } else {
            (before + length).checked_sub(1)? + length - (steps - 1).checked_rem(length)?
        };
        places.get(wanted.checked_rem(length)?).copied()
    }

    pub fn go_to_unknown_word(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<UnknownWord> {
        let word = self
            .unknown_word_at_caret()
            .filter(|word| word.selection() != self.page.selection())
            .or_else(|| self.next_unknown_word())?;
        self.change(window, cx, |page| {
            page.select(word.selection());
            Ok(())
        });
        Some(word)
    }

    pub fn corrections(&self, word: &UnknownWord, cx: &App) -> Vec<String> {
        let Spelling(Some(wanted)) = self.worn::<Spelling>(cx) else {
            return Vec::new();
        };
        let wanted = wanted.for_chapter(self.page.document());
        let text = self.page.document().node(word.node);
        let marks = text.and_then(|node| node.text()?.marks_at(word.range.start));
        let language = marks.and_then(|marks| marks.language.clone());
        let speller = Speller::for_language(&language.unwrap_or(wanted.language));
        speller.map_or_else(Vec::new, |speller| {
            speller.suggestions(&word.text, &wanted.own_words)
        })
    }

    pub fn correct_word(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(word) = self.unknown_word_at_caret() else {
            return;
        };
        let replacement = TextReplacement {
            node: word.node,
            from: word.range.start,
            to: word.range.end,
            text: text.to_owned(),
        };
        let selection = word.selection();
        let edit = edit::replace_text(self.page.document(), selection, &[replacement]);
        self.commit(edit, window, cx);
    }

    pub fn unknown_words_in(&self, node: Id) -> Vec<Range<CharOffset>> {
        let is_being_typed = |range: &Range<CharOffset>| {
            let end = Position {
                node,
                offset: range.end,
            };
            self.spelled.typed_to == Some(end)
        };
        let mut ranges = self.found_in(node);
        ranges.retain(|range| !is_being_typed(range));
        ranges
    }
}
