use super::button::{button, tick_mark};
use super::dialogs::{Dismiss, field, heading, styled_frame};
use super::fields::DISABLED_OPACITY;
use crate::editor::{EditorView, PagePreview};
use crate::files::Chapter;
use crate::theme::{RADIUS, Theme};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render, Role, ScrollHandle,
    StatefulInteractiveElement, Styled, Subscription, Task, Window, div, prelude::FluentBuilder,
    px,
};
use gpui_base::A11yDisabledExt;
use gpui_component::FocusTrapElement;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::scroll::ScrollableElement;
use odist_core::edit::{self, RevisedPart, Revision, RevisionError};
use odist_core::{Document, Id, Selection, Transaction};
use odist_interchange::Assets;
use odist_text::Fonts;
use odist_workspace::ChapterContents;

const WIDTH: f32 = 920.0;
const HEIGHT: f32 = 620.0;
const AROUND: f32 = 32.0;
const LIST_WIDTH: f32 = 236.0;
const ROW: f32 = 34.0;
const DOT: f32 = 11.0;
const LINE: f32 = 2.0;
const LONGEST_NAME: usize = 80;

pub struct RevisionsClosed;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    New,
    Delete,
    Changes,
    Show,
    Done,
}

impl Act {
    const COUNT: usize = 5;
}

pub struct RevisionsDialog {
    chapter: Entity<Chapter>,
    view: Entity<EditorView>,
    part: Id,
    chosen: Id,
    shows_changes: bool,
    name: Entity<InputState>,
    preview: Entity<PagePreview>,
    container: FocusHandle,
    list: FocusHandle,
    list_scroll: ScrollHandle,
    buttons: [FocusHandle; Act::COUNT],
    reading: Option<Task<()>>,
    _typing: Subscription,
}

impl EventEmitter<RevisionsClosed> for RevisionsDialog {}

impl RevisionsDialog {
    pub fn new(
        chapter: Entity<Chapter>,
        view: Entity<EditorView>,
        part: Id,
        fonts: Fonts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Name"));
        let typing = cx.subscribe_in(&name, window, |dialog, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } => {
                dialog.accept_name(window, cx);
                window.focus(&dialog.list, cx);
            }
            InputEvent::Blur => dialog.accept_name(window, cx),
            _ => {}
        });
        let mut dialog = Self {
            chapter,
            view,
            part,
            chosen: Id::NIL,
            shows_changes: true,
            name,
            preview: cx.new(|_| PagePreview::new(fonts)),
            container: cx.focus_handle(),
            list: cx.focus_handle().tab_stop(true),
            list_scroll: ScrollHandle::new(),
            buttons: std::array::from_fn(|_| cx.focus_handle()),
            reading: None,
            _typing: typing,
        };
        if let Some(part) = dialog.part(cx) {
            dialog.choose(part.shown, window, cx);
        }
        dialog
    }

    fn part(&self, cx: &App) -> Option<RevisedPart> {
        let parts = edit::revised_parts(self.view.read(cx).page().document());
        parts.into_iter().find(|part| part.id == self.part)
    }

    fn choose(&mut self, revision: Id, window: &mut Window, cx: &mut Context<Self>) {
        self.chosen = revision;
        self.refresh(window, cx);
    }

    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(part) = self.part(cx) else {
            cx.emit(RevisionsClosed);
            return;
        };
        if let Some(index) = part.revisions.iter().position(|one| one.id == self.chosen) {
            let name = part.revisions.get(index).map(|one| one.name.clone());
            self.list_scroll.scroll_to_item(index);
            self.name.update(cx, |field, cx| {
                field.set_value(name.unwrap_or_default(), window, cx);
            });
        }
        if let Some(document) = self.previewed(&part, cx) {
            self.show_preview(document, cx);
        }
        cx.notify();
    }

    fn previewed(&self, part: &RevisedPart, cx: &App) -> Option<Document> {
        let document = self.view.read(cx).page().document();
        let chosen = edit::revision_content(document, part, self.chosen)?;
        let base = self.compared_with(part).filter(|_| self.shows_changes);
        let base = base.and_then(|base| edit::revision_content(document, part, base.id));
        Some(match base {
            Some(base) => edit::compared(&base, &chosen),
            None => chosen,
        })
    }

    fn compared_with<'a>(&self, part: &'a RevisedPart) -> Option<&'a Revision> {
        let find = |id: Id| part.revisions.iter().position(|one| one.id == id);
        let chosen = find(self.chosen)?;
        let index = if self.chosen == part.shown {
            chosen.checked_sub(1).unwrap_or(1)
        } else {
            find(part.shown)?
        };
        part.revisions.get(index)
    }

    fn show_preview(&mut self, document: Document, cx: &mut Context<Self>) {
        self.put_in_preview(document.clone(), Assets::new(), cx);
        let reading = self.chapter.read(cx).read_pictures(&document, cx);
        self.reading = Some(cx.spawn(async move |dialog, cx| {
            let assets = reading.await;
            if assets.is_empty() {
                return;
            }
            let _ = dialog.update(cx, |dialog, cx| dialog.put_in_preview(document, assets, cx));
        }));
    }

    fn put_in_preview(&self, document: Document, assets: Assets, cx: &mut Context<Self>) {
        let styles = self.view.read(cx).page().shared_styles();
        let contents = ChapterContents { document, assets };
        self.preview.update(cx, |preview, cx| {
            preview.show_without_pages(contents, &styles, cx);
        });
    }

    fn change(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&Document, Selection) -> Result<Transaction, RevisionError>,
    ) {
        self.view.update(cx, |view, cx| {
            let page = view.page();
            match change(page.document(), page.selection()) {
                Ok(edit) if edit.is_empty() => {}
                Ok(edit) => view.commit(edit, window, cx),
                Err(error) => view.tell_of_revisions(error, cx),
            }
        });
    }

    fn accept_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed: String = self
            .name
            .read(cx)
            .value()
            .chars()
            .take(LONGEST_NAME)
            .collect();
        let (part, chosen) = (self.part, self.chosen);
        let is_known = self.part(cx).is_some_and(|part| {
            let mut revisions = part.revisions.iter();
            revisions.any(|one| one.id == chosen && one.name == typed.trim())
        });
        if is_known {
            return;
        }
        self.change(window, cx, |document, selection| {
            edit::rename_revision(document, selection, part, chosen, &typed)
        });
        self.refresh(window, cx);
    }

    fn can(&self, act: Act, cx: &App) -> bool {
        let is_shown = self.part(cx).is_none_or(|part| part.shown == self.chosen);
        match act {
            Act::Show => !is_shown,
            Act::Delete | Act::New | Act::Changes | Act::Done => true,
        }
    }

    fn act(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        self.accept_name(window, cx);
        if !self.can(act, cx) {
            return;
        }
        let (part, chosen) = (self.part, self.chosen);
        match act {
            Act::New => {
                let known = self.part(cx);
                self.change(window, cx, |document, selection| {
                    let place = known.and_then(|part| part.place.range(document));
                    let (anchor, caret) = place.ok_or(RevisionError::Unknown)?;
                    let whole = Selection { anchor, caret };
                    let edit = edit::create_revision(document, whole, Id::NIL, 0)?;
                    Ok(Transaction {
                        selection_before: Some(selection),
                        selection_after: Some(selection),
                        ..edit
                    })
                });
                if let Some(part) = self.part(cx) {
                    self.choose(part.shown, window, cx);
                    self.name.update(cx, |name, cx| {
                        name.focus(window, cx);
                        name.select_all(window, cx);
                    });
                }
            }
            Act::Delete => {
                self.change(window, cx, |document, selection| {
                    edit::delete_revision(document, selection, part, chosen)
                });
                window.focus(&self.list, cx);
                match self.part(cx) {
                    Some(part) => self.choose(part.shown, window, cx),
                    None => cx.emit(RevisionsClosed),
                }
            }
            Act::Changes => {
                self.shows_changes = !self.shows_changes;
                self.refresh(window, cx);
            }
            Act::Show => {
                self.change(window, cx, |document, selection| {
                    edit::show_revision(document, selection, part, chosen)
                });
                self.refresh(window, cx);
                window.focus(&self.list, cx);
            }
            Act::Done => cx.emit(RevisionsClosed),
        }
    }

    fn step(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(part) = self.part(cx) else {
            return;
        };
        let modifiers = event.keystroke.modifiers;
        if modifiers.modified() {
            return;
        }
        let current = part.revisions.iter().position(|one| one.id == self.chosen);
        let current = current.unwrap_or(0);
        let next = match event.keystroke.key.as_str() {
            "down" => current + 1,
            "up" => current.saturating_sub(1),
            "home" => 0,
            "end" => part.revisions.len().saturating_sub(1),
            "enter" => {
                cx.stop_propagation();
                self.act(Act::Show, window, cx);
                return;
            }
            "delete" => {
                cx.stop_propagation();
                self.act(Act::Delete, window, cx);
                return;
            }
            "f2" => {
                cx.stop_propagation();
                self.name.update(cx, |name, cx| {
                    name.focus(window, cx);
                    name.select_all(window, cx);
                });
                return;
            }
            _ => return,
        };
        cx.stop_propagation();
        if let Some(next) = part.revisions.get(next).filter(|_| next != current) {
            self.choose(next.id, window, cx);
        }
    }

    fn button(&self, act: Act, label: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let is_enabled = self.can(act, cx);
        let focus = self.buttons[act as usize].clone().tab_stop(is_enabled);
        button(label, label, &focus, cx)
            .track_focus(&focus)
            .when(!is_enabled, |button| button.opacity(DISABLED_OPACITY))
            .when(is_enabled, |button| {
                button.on_click(cx.listener(move |dialog, _, window, cx| {
                    dialog.act(act, window, cx);
                }))
            })
            .a11y_disabled(!is_enabled)
            .into_any_element()
    }

    fn list_row(
        &self,
        index: usize,
        part: &RevisedPart,
        revision: &Revision,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = Theme::of(cx);
        let is_chosen = revision.id == self.chosen;
        let is_shown = revision.id == part.shown;
        let (selector, id) = (format!("revision-{}", revision.name), revision.id);
        let label = if is_shown {
            format!("{}, shown on the page", revision.name)
        } else {
            revision.name.clone()
        };
        let line = |is_there: bool| {
            let line = div().w(px(LINE)).flex_1();
            line.when(is_there, |line| line.bg(theme.accent))
        };
        let graph = div()
            .flex_none()
            .h(px(ROW))
            .w(px(DOT))
            .flex()
            .flex_col()
            .items_center()
            .child(line(index > 0))
            .child(
                div()
                    .flex_none()
                    .size(px(DOT))
                    .rounded(px(DOT))
                    .border_2()
                    .border_color(theme.accent)
                    .when(is_shown, |dot| dot.bg(theme.accent)),
            )
            .child(line(index + 1 < part.revisions.len()));
        div()
            .id(("revision", index))
            .debug_selector(move || selector)
            .role(Role::ListBoxOption)
            .aria_label(label)
            .aria_selected(is_chosen)
            .when(
                is_chosen,
                StatefulInteractiveElement::aria_active_descendant,
            )
            .flex_none()
            .h(px(ROW))
            .px(px(9.0))
            .flex()
            .items_center()
            .gap(px(9.0))
            .rounded(RADIUS)
            .border_1()
            .border_color(if is_chosen && self.list.is_focused(window) {
                theme.accent
            } else {
                theme.border.opacity(0.0)
            })
            .map(|row| match is_chosen {
                true => row.bg(theme.accent_soft),
                false => row.hover(|style| style.bg(theme.hover)),
            })
            .child(graph)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(revision.name.clone()),
            )
            .on_click(cx.listener(move |dialog, _, window, cx| {
                dialog.accept_name(window, cx);
                window.focus(&dialog.list, cx);
                dialog.choose(id, window, cx);
            }))
            .into_any_element()
    }

    fn left_side(&self, part: &RevisedPart, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let mut rows = Vec::new();
        for (index, revision) in part.revisions.iter().enumerate() {
            rows.push(self.list_row(index, part, revision, window, cx));
        }
        let list = div()
            .id("revisions-list")
            .role(Role::ListBox)
            .aria_label("Revisions")
            .track_focus(&self.list)
            .on_key_down(cx.listener(Self::step))
            .size_full()
            .track_scroll(&self.list_scroll)
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .children(rows);
        let list = div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(list)
            .vertical_scrollbar(&self.list_scroll);
        let buttons = div()
            .flex()
            .gap(px(4.0))
            .child(self.button(Act::New, "New", cx))
            .child(self.button(Act::Delete, "Delete", cx));
        div()
            .flex_none()
            .w(px(LIST_WIDTH))
            .h_full()
            .p(px(14.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .border_r_1()
            .border_color(Theme::of(cx).border)
            .child(heading("Revisions"))
            .child(list)
            .child(buttons)
            .into_any_element()
    }

    fn changes_switch(&self, part: &RevisedPart, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::of(cx);
        let base = self.compared_with(part);
        let base = base.map_or_else(String::new, |base| base.name.clone());
        let label = format!("Changes compared with “{base}”");
        div()
            .id("show-changes")
            .debug_selector(|| "show-changes".into())
            .role(Role::CheckBox)
            .aria_label(label.clone())
            .aria_selected(self.shows_changes)
            .track_focus(&self.buttons[Act::Changes as usize].clone().tab_stop(true))
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(4.0))
            .rounded(RADIUS)
            .border_1()
            .border_color(theme.border.opacity(0.0))
            .focus(|style| style.border_color(theme.accent))
            .child(tick_mark(self.shows_changes, cx))
            .child(div().min_w_0().truncate().child(label))
            .on_click(cx.listener(|dialog, _, window, cx| dialog.act(Act::Changes, window, cx)))
            .into_any_element()
    }

    fn right_side(
        &self,
        part: &RevisedPart,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = Input::new(&self.name).aria_label("Name of the revision");
        let name = div()
            .debug_selector(|| "revision-name".into())
            .flex_none()
            .flex()
            .child(field(&self.name, name, window, cx));
        let preview = div()
            .flex_1()
            .min_h_0()
            .rounded(RADIUS)
            .border_1()
            .border_color(Theme::of(cx).border)
            .overflow_hidden()
            .child(self.preview.clone());
        let bottom = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(self.changes_switch(part, cx)),
            )
            .child(self.button(Act::Show, "Show on the page", cx))
            .child(self.button(Act::Done, "Done", cx));
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .p(px(14.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(name)
            .child(preview)
            .child(bottom)
            .into_any_element()
    }
}

impl Focusable for RevisionsDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.list.clone()
    }
}

impl Render for RevisionsDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let room = window.viewport_size();
        let width = (f32::from(room.width) - AROUND).min(WIDTH);
        let height = (f32::from(room.height) - AROUND).min(HEIGHT);
        let part = self.part(cx);
        let sides = part.map(|part| {
            [
                self.left_side(&part, window, cx),
                self.right_side(&part, window, cx),
            ]
        });
        styled_frame(width, cx)
            .role(Role::Dialog)
            .aria_label("Revisions")
            .debug_selector(|| "revisions-dialog".into())
            .h(px(height))
            .flex()
            .on_action(cx.listener(|dialog, _: &Dismiss, window, cx| {
                dialog.act(Act::Done, window, cx);
            }))
            .children(sides.into_iter().flatten())
            .focus_trap("revisions-dialog", &self.container)
    }
}
