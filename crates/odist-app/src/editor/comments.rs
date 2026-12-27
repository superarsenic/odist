use super::notice::Refusal;
use super::page::Page;
use super::view::EditorView;
use gpui::{App, AppContext, Context, Entity, Focusable, Global, Subscription, Window};
use gpui_component::input::{InputEvent, TextareaState};
use odist_core::edit::{self, Author, Comment, Remark};
use odist_core::{Id, Position, Selection};
use odist_vim::Place;
use std::cmp::Ordering;
use std::rc::Rc;

const MOST_ROWS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommentCommand {
    Add,
    Answer,
    Change,
    Resolve,
    Revise,
    Delete,
    Next,
    Previous,
}

impl CommentCommand {
    pub fn called(id: &str) -> Option<Self> {
        match id.strip_prefix("editor.comment.")? {
            "add" => Some(Self::Add),
            "answer" => Some(Self::Answer),
            "change" => Some(Self::Change),
            "resolve" => Some(Self::Resolve),
            "revise" => Some(Self::Revise),
            "delete" => Some(Self::Delete),
            "next" => Some(Self::Next),
            "previous" => Some(Self::Previous),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Writer {
    pub id: Id,
    pub name: String,
}

impl Global for Writer {}

impl Writer {
    pub fn of(cx: &App) -> Self {
        cx.try_global::<Self>().cloned().unwrap_or(Self {
            id: Id::NIL,
            name: String::new(),
        })
    }

    pub fn name_on(&self, remark: &Remark) -> String {
        self.name_for(&remark.author_name, remark.author)
    }

    pub fn name_for(&self, name: &str, author: Id) -> String {
        match (name, author == self.id) {
            ("", true) => "You".to_owned(),
            ("", false) => "Unknown author".to_owned(),
            (name, _) => name.to_owned(),
        }
    }

    fn author(&self) -> Author<'_> {
        Author {
            id: self.id,
            name: &self.name,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wanted {
    New,
    Answer(Id),
    Change { thread: Id, remark: Id },
}

impl Wanted {
    pub(super) fn thread(self) -> Option<Id> {
        match self {
            Self::New => None,
            Self::Answer(thread) | Self::Change { thread, .. } => Some(thread),
        }
    }
}

pub(super) struct Written {
    pub(super) wanted: Wanted,
    pub(super) text: Entity<TextareaState>,
    _keys: Subscription,
}

#[derive(Clone)]
pub(super) struct Pinned {
    anchor: Place,
    caret: Place,
}

impl Pinned {
    fn at(selection: Selection) -> Self {
        Self {
            anchor: Place::at(selection.anchor),
            caret: Place::at(selection.caret),
        }
    }

    pub(super) fn follow(&mut self, transaction: &odist_core::Transaction) {
        self.anchor.follow(transaction);
        self.caret.follow(transaction);
    }

    fn selection(&self) -> Selection {
        Selection {
            anchor: self.anchor.position(),
            caret: self.caret.position(),
        }
    }
}

impl Page {
    pub fn comments(&self) -> Rc<[Comment]> {
        let mut seen = self.commented.borrow_mut();
        let revision = self.revision();
        match &*seen {
            Some((known, comments)) if *known == revision => Rc::clone(comments),
            _ => {
                let comments: Rc<[Comment]> = edit::comments(self.document()).into();
                *seen = Some((revision, Rc::clone(&comments)));
                comments
            }
        }
    }

    fn holds_caret(&self, comment: &Comment) -> bool {
        let caret = self.selection().caret;
        let order = |one, other| self.document().compare_positions(one, other);
        order(comment.start, caret).is_some_and(Ordering::is_le)
            && order(caret, comment.end).is_some_and(Ordering::is_le)
    }

    pub fn comment_at_caret(&self) -> Option<Comment> {
        self.comment_at_caret_among(&self.comments())
    }

    fn comment_at_caret_among(&self, comments: &[Comment]) -> Option<Comment> {
        let around = comments.iter().filter(|comment| self.holds_caret(comment));
        let innermost = around.max_by(|one, other| {
            let order = self.document().compare_positions(one.start, other.start);
            let created = one.remark.created_ms.cmp(&other.remark.created_ms);
            order.unwrap_or(Ordering::Equal).then(created)
        });
        innermost.cloned()
    }

    fn revise_comment(&mut self, comment: Id) -> Result<(), Refusal> {
        let (document, selection) = (self.document(), self.selection());
        let now = super::page::now();
        let edit = edit::create_revision_for_comment(document, selection, comment, Id::NIL, now)?;
        self.commit(edit)?;
        self.show_caret();
        Ok(())
    }

    fn write_comment(
        &mut self,
        wanted: Wanted,
        writer: &Writer,
        text: &str,
    ) -> Result<(), Refusal> {
        let (document, selection) = (self.document(), self.selection());
        let now = super::page::now();
        let edit = match wanted {
            Wanted::New => {
                let pinned = self.pinned.as_ref().map(Pinned::selection);
                let pinned = pinned.filter(|pinned| document.holds_selection(*pinned));
                let place = pinned.unwrap_or(selection);
                edit::add_comment(document, place, writer.author(), text, now)?
            }
            Wanted::Answer(thread) => {
                edit::reply_to_comment(document, selection, thread, writer.author(), text, now)?
            }
            Wanted::Change { remark, .. } => {
                edit::change_comment(document, selection, remark, text)?
            }
        };
        self.commit(edit)
    }
}

#[derive(Default)]
pub(super) struct Remarks {
    pub(super) written: Option<Written>,
    pub(super) chosen: Option<Id>,
    pub(super) closed: Option<Id>,
    pub(super) pointed: Option<Id>,
    pub(super) are_in_panel: bool,
    pub(super) buttons: std::collections::HashMap<(Id, &'static str), gpui::FocusHandle>,
}

impl EditorView {
    pub fn is_writing_comment(&self, window: &Window, cx: &App) -> bool {
        let written = self.remarks.written.as_ref();
        written.is_some_and(|written| written.text.focus_handle(cx).is_focused(window))
    }

    pub(super) fn active_comment(&self, shown: &[Comment]) -> Option<Id> {
        let written = self.remarks.written.as_ref();
        if let Some(written) = written {
            return written.wanted.thread();
        }
        let chosen = shown.iter().find(|comment| {
            Some(comment.remark.id) == self.remarks.chosen && self.page.holds_caret(comment)
        });
        let active = chosen
            .cloned()
            .or_else(|| self.page.comment_at_caret_among(shown));
        active.map(|comment| comment.remark.id)
    }

    pub fn remark_being_written(&self) -> Option<Wanted> {
        self.remarks.written.as_ref().map(|written| written.wanted)
    }

    pub fn show_comments_in_panel(&mut self, are_in_panel: bool, cx: &mut Context<Self>) {
        if self.remarks.are_in_panel != are_in_panel {
            self.remarks.are_in_panel = are_in_panel;
            cx.notify();
        }
    }

    pub fn comment_in_use(&self) -> Option<Id> {
        self.active_comment(&self.page.comments())
    }

    pub fn go_to_words_of_comment(&mut self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        let comments = self.page.comments();
        let comment = comments.iter().find(|comment| comment.remark.id == id);
        if let Some(comment) = comment {
            self.choose_comment(id, comment.start, window, cx);
        }
    }

    fn comment_to_act_on(&self, cx: &App) -> Option<Comment> {
        let shown = if self.remarks.are_in_panel {
            self.page.comments().to_vec()
        } else {
            self.shown_comments(cx)
        };
        let active = self.active_comment(&shown);
        let active = shown
            .into_iter()
            .find(|comment| Some(comment.remark.id) == active);
        active.or_else(|| self.page.comment_at_caret())
    }

    pub(super) fn run_on_comment(
        &mut self,
        command: CommentCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match command {
            CommentCommand::Add => self.write_remark(Wanted::New, window, cx),
            CommentCommand::Next => self.go_to_comment(true, window, cx),
            CommentCommand::Previous => self.go_to_comment(false, window, cx),
            _ => {
                let Some(comment) = self.comment_to_act_on(cx) else {
                    return;
                };
                let thread = comment.remark.id;
                match command {
                    CommentCommand::Answer => {
                        self.write_remark(Wanted::Answer(thread), window, cx);
                    }
                    CommentCommand::Change => {
                        let remark = thread;
                        self.write_remark(Wanted::Change { thread, remark }, window, cx);
                    }
                    CommentCommand::Resolve => {
                        self.resolve_comment(thread, !comment.is_resolved, window, cx);
                    }
                    CommentCommand::Revise => self.revise_comment(thread, window, cx),
                    _ => self.delete_remark(thread, window, cx),
                }
            }
        }
    }

    fn go_to_comment(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.shown_comments(cx);
        if shown.is_empty() {
            return;
        }
        let count = shown.len();
        let active = self.active_comment(&shown);
        let active = shown
            .iter()
            .position(|comment| Some(comment.remark.id) == active);
        let caret = self.page.selection().caret;
        let after_caret = shown.iter().position(|comment| {
            let order = self.page.document().compare_positions(comment.start, caret);
            order.is_some_and(Ordering::is_gt)
        });
        let index = match (active, forward) {
            (Some(active), true) => (active + 1) % count,
            (Some(active), false) => (active + count - 1) % count,
            (None, true) => after_caret.unwrap_or(0),
            (None, false) => (after_caret.unwrap_or(count) + count - 1) % count,
        };
        let comment = &shown[index];
        self.choose_comment(comment.remark.id, comment.start, window, cx);
    }

    pub(super) fn choose_comment(
        &mut self,
        id: Id,
        start: Position,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.returns_to_unfinished_remark(window, cx) {
            return;
        }
        self.leave_remark(window, cx);
        self.remarks.chosen = Some(id);
        self.remarks.closed = None;
        self.change(window, cx, |page| {
            page.select(Selection::at(start));
            page.show_caret();
            Ok(())
        });
    }

    pub(super) fn write_remark(
        &mut self,
        wanted: Wanted,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.page.composed_text().is_some() {
            return;
        }
        if let Some(written) = &self.remarks.written
            && written.wanted == wanted
        {
            let focus = written.text.focus_handle(cx);
            window.focus(&focus, cx);
            return;
        }
        if self.returns_to_unfinished_remark(window, cx) {
            return;
        }
        let known = match wanted {
            Wanted::Change { remark, .. } => self.text_of_remark(remark),
            Wanted::New => {
                self.page.pinned = Some(Pinned::at(self.page.selection()));
                String::new()
            }
            Wanted::Answer(_) => String::new(),
        };
        let text = cx.new(|cx| {
            let mut text = TextareaState::new(window, cx).submit_on_enter(true);
            text.set_auto_grow(1, MOST_ROWS, cx);
            text.set_value(known, window, cx);
            text
        });
        let keys =
            cx.subscribe_in(
                &text,
                window,
                |view, _, event: &InputEvent, window, cx| match event {
                    InputEvent::PressEnter { shift: false, .. } => view.keep_remark(window, cx),
                    InputEvent::Change => cx.notify(),
                    _ => {}
                },
            );
        let focus = text.focus_handle(cx);
        self.remarks.closed = None;
        self.remarks.written = Some(Written {
            wanted,
            text,
            _keys: keys,
        });
        window.focus(&focus, cx);
        cx.notify();
    }

    fn text_of_remark(&self, id: Id) -> String {
        let comments = self.page.comments();
        let mut remarks = comments
            .iter()
            .flat_map(|comment| std::iter::once(&comment.remark).chain(&comment.replies));
        let remark = remarks.find(|remark| remark.id == id);
        remark.map_or_else(String::new, |remark| remark.text.clone())
    }

    pub(super) fn keep_remark(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(written) = &self.remarks.written else {
            return;
        };
        let (wanted, text) = (written.wanted, written.text.read(cx).value().to_string());
        if text.trim().is_empty() {
            return;
        }
        let writer = Writer::of(cx);
        self.leave_remark_open(window, cx);
        self.change(window, cx, |page| {
            let kept = page.write_comment(wanted, &writer, &text);
            page.pinned = None;
            kept
        });
    }

    fn leave_remark_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.remarks.written.take().is_some() {
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    pub(super) fn leave_remark(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_remark_open(window, cx);
        self.page.pinned = None;
        if !self.focus.is_focused(window) {
            window.focus(&self.focus, cx);
        }
    }

    fn returns_to_unfinished_remark(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.leave_empty_remark(cx);
        let Some(written) = &self.remarks.written else {
            return false;
        };
        let focus = written.text.focus_handle(cx);
        window.focus(&focus, cx);
        cx.notify();
        true
    }

    pub(super) fn leave_empty_remark(&mut self, cx: &mut Context<Self>) {
        let is_untouched = self.remarks.written.as_ref().is_some_and(|written| {
            let text = written.text.read(cx).value();
            match written.wanted {
                Wanted::Change { remark, .. } => *text == *self.text_of_remark(remark),
                _ => text.trim().is_empty(),
            }
        });
        if is_untouched {
            self.remarks.written = None;
            self.page.pinned = None;
            cx.notify();
        }
    }

    pub(super) fn resolve_comment(
        &mut self,
        id: Id,
        is_resolved: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.returns_to_unfinished_remark(window, cx) {
            return;
        }
        self.leave_remark(window, cx);
        self.change(window, cx, |page| {
            let edit = edit::resolve_comment(page.document(), page.selection(), id, is_resolved)?;
            page.commit(edit)
        });
    }

    pub(super) fn revise_comment(&mut self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        if self.returns_to_unfinished_remark(window, cx) {
            return;
        }
        self.leave_remark(window, cx);
        self.remarks.chosen = Some(id);
        self.change(window, cx, |page| page.revise_comment(id));
    }

    pub fn point_at_comment(&mut self, id: Id, is_over: bool, cx: &mut Context<Self>) {
        let pointed = &mut self.remarks.pointed;
        if is_over {
            *pointed = Some(id);
        } else if *pointed == Some(id) {
            *pointed = None;
        }
        cx.notify();
    }

    pub(super) fn delete_remark(&mut self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        if self.returns_to_unfinished_remark(window, cx) {
            return;
        }
        self.leave_remark(window, cx);
        self.change(window, cx, |page| {
            let edit = edit::delete_comment(page.document(), page.selection(), id)?;
            page.commit(edit)
        });
    }

    pub(super) fn pinned_selection(&self) -> Option<Selection> {
        let selection = self.page.pinned.as_ref()?.selection();
        let document = self.page.document();
        document.holds_selection(selection).then_some(selection)
    }
}
