use super::button::button;
use super::dialogs::field;
use super::fields::section;
use super::main_window::MainWindow;
use super::palette_entries::{Choice, Entry, Offered, Pick, PickSearch};
use crate::editor::EditorView;
use crate::theme::{Theme, small_font_size};
use crate::theme::{px, space};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, Focusable, InteractiveElement,
    IntoElement, KeyBinding, KeyDownEvent, MouseButton, ParentElement, Render, Role,
    StatefulInteractiveElement, Styled, Subscription, Window, actions, div, prelude::FluentBuilder,
    transparent_black,
};
use gpui_component::input::{Input, InputEvent, InputState};
use odist_core::edit::{self, Version, Versions};
use odist_core::{Document, Id};

actions!(versions, [LeaveName]);

const CONTEXT: &str = "OdistVersionName";
const LONGEST_NAME: usize = 80;
const AROUND: f32 = 8.0;

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", LeaveName, Some(CONTEXT))]);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    Update,
    Rename,
    Delete,
    Keep,
    Leave,
}

impl Act {
    const COUNT: usize = 5;

    const fn label(self) -> &'static str {
        match self {
            Self::Update => "Update",
            Self::Rename => "Rename",
            Self::Delete => "Delete",
            Self::Keep => "Save",
            Self::Leave => "Cancel",
        }
    }
}

struct Naming {
    version: Option<Id>,
    name: Entity<InputState>,
    _keys: Subscription,
}

pub struct VersionList {
    view: Option<Entity<EditorView>>,
    seen: Option<(Id, u64)>,
    versions: Versions,
    is_changed: bool,
    rows: Vec<FocusHandle>,
    reached: usize,
    naming: Option<Naming>,
    buttons: [FocusHandle; Act::COUNT],
}

fn heading_for(count: usize) -> String {
    match count {
        0 => "VERSIONS".to_owned(),
        _ => format!("VERSIONS · {count}"),
    }
}

fn shown_version(versions: &Versions) -> Option<&Version> {
    let mut list = versions.list.iter();
    list.find(|version| Some(version.id) == versions.shown)
}

fn has_changed(versions: &Versions, document: &Document) -> bool {
    shown_version(versions).is_some_and(|version| version.is_changed(document))
}

impl VersionList {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            view: None,
            seen: None,
            versions: Versions::default(),
            is_changed: false,
            rows: Vec::new(),
            reached: 0,
            naming: None,
            buttons: std::array::from_fn(|_| cx.focus_handle()),
        }
    }

    pub fn follow(&mut self, view: Option<Entity<EditorView>>, cx: &mut Context<Self>) {
        let page = view.as_ref().map(|view| view.read(cx).page());
        let seen = page.map(|page| (page.document().id(), page.revision()));
        if self.view == view && self.seen == seen {
            return;
        }
        let known = self.versions.shown;
        self.versions = page.map_or_else(Versions::default, |page| Versions::of(page.document()));
        self.is_changed = page.is_some_and(|page| has_changed(&self.versions, page.document()));
        if self.seen.map(|(document, _)| document) != seen.map(|(document, _)| document) {
            self.naming = None;
        }
        self.rows
            .resize_with(self.versions.list.len(), || cx.focus_handle());
        let last = self.rows.len().saturating_sub(1);
        self.reached = self.reached.min(last);
        if known != self.versions.shown {
            self.reached = self.shown_row().unwrap_or(self.reached);
        }
        self.view = view;
        self.seen = seen;
        cx.notify();
    }

    pub fn is_empty(&self) -> bool {
        self.versions.list.is_empty() && self.naming.is_none()
    }

    fn shown_row(&self) -> Option<usize> {
        let mut list = self.versions.list.iter();
        list.position(|version| Some(version.id) == self.versions.shown)
    }

    pub fn name_a_new_one(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start_naming(None, self.versions.next_name(), window, cx);
    }

    fn start_naming(
        &mut self,
        version: Option<Id>,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = cx.new(|cx| InputState::new(window, cx).default_value(name));
        name.update(cx, |name, cx| {
            name.focus(window, cx);
            name.select_all(window, cx);
        });
        let keys = cx.subscribe_in(&name, window, |list, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                list.act(Act::Keep, window, cx);
            }
        });
        self.naming = Some(Naming {
            version,
            name,
            _keys: keys,
        });
        cx.notify();
    }

    fn leave_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.naming.take().is_some() {
            self.return_focus(window, cx);
            cx.notify();
        }
    }

    fn return_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(row) = self.rows.get(self.reached) {
            window.focus(row, cx);
        } else if let Some(view) = &self.view {
            window.focus(&view.focus_handle(cx), cx);
        }
    }

    fn keep_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(naming), Some(view)) = (&self.naming, self.view.clone()) else {
            return;
        };
        let version = naming.version;
        let typed = naming.name.read(cx).value();
        let typed: String = typed.chars().take(LONGEST_NAME).collect();
        let is_kept = view.update(cx, |view, cx| {
            view.change_revisions(window, cx, |document, selection| match version {
                Some(version) => edit::rename_version(document, selection, version, &typed),
                None => edit::save_version(document, selection, &typed),
            })
        });
        if is_kept {
            self.naming = None;
            self.follow(Some(view), cx);
            self.return_focus(window, cx);
            cx.notify();
        }
    }

    fn act(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        let reached = self.versions.list.get(self.reached).cloned();
        match (act, reached) {
            (Act::Keep, _) => self.keep_name(window, cx),
            (Act::Leave, _) => self.leave_name(window, cx),
            (Act::Rename, Some(version)) => {
                self.start_naming(Some(version.id), version.name, window, cx);
            }
            (Act::Update | Act::Delete, Some(version)) => {
                let Some(view) = self.view.clone() else {
                    return;
                };
                view.update(cx, |view, cx| {
                    view.change_revisions(window, cx, |document, selection| match act {
                        Act::Update => edit::update_version(document, selection, version.id),
                        _ => edit::delete_version(document, selection, version.id),
                    })
                });
                self.follow(Some(view), cx);
                self.return_focus(window, cx);
            }
            (Act::Update | Act::Rename | Act::Delete, None) => {}
        }
    }

    fn show(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let version = self.versions.list.get(index).map(|version| version.id);
        if let (Some(version), Some(view)) = (version, self.view.clone()) {
            self.reached = index;
            view.update(cx, |view, cx| view.show_version(version, window, cx));
            self.follow(Some(view), cx);
        }
    }

    fn step(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let is_on_row = self.rows.iter().any(|row| row.is_focused(window));
        if event.keystroke.modifiers.modified() || !is_on_row {
            return;
        }
        let next = match event.keystroke.key.as_str() {
            "down" => self.reached + 1,
            "up" => self.reached.saturating_sub(1),
            "home" => 0,
            "end" => self.rows.len().saturating_sub(1),
            "delete" => {
                cx.stop_propagation();
                self.act(Act::Delete, window, cx);
                return;
            }
            _ => return,
        };
        cx.stop_propagation();
        if let Some(row) = self.rows.get(next) {
            window.focus(row, cx);
            self.reached = next;
            cx.notify();
        }
    }

    fn button(&self, act: Act, cx: &mut Context<Self>) -> AnyElement {
        let label = act.label();
        button(label, label, &self.buttons[act as usize], cx)
            .debug_selector(move || format!("version-{label}"))
            .px(px(AROUND))
            .text_size(small_font_size())
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(move |list, _, window, cx| list.act(act, window, cx)))
            .into_any_element()
    }

    fn buttons(&self, acts: &[Act], cx: &mut Context<Self>) -> AnyElement {
        let mut buttons = Vec::new();
        for act in acts {
            buttons.push(self.button(*act, cx));
        }
        let row = div().flex().flex_wrap().gap(space(6.0));
        row.children(buttons).into_any_element()
    }

    fn name_field(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let naming = self.naming.as_ref()?;
        let input = Input::new(&naming.name).aria_label("Name of the version");
        let part = div()
            .key_context(CONTEXT)
            .debug_selector(|| "version-name".into())
            .on_action(cx.listener(|list, _: &LeaveName, window, cx| {
                list.leave_name(window, cx);
            }))
            .flex()
            .flex_col()
            .gap(space(6.0))
            .child(
                div()
                    .flex()
                    .child(field(&naming.name, input, window, cx).min_w_0()),
            )
            .child(self.buttons(&[Act::Keep, Act::Leave], cx));
        Some(part.into_any_element())
    }

    fn row(&self, index: usize, version: &Version, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = Theme::of(cx);
        let handle = self.rows.get(index)?.clone();
        let is_shown = Some(version.id) == self.versions.shown;
        let is_changed = is_shown && self.is_changed;
        let state = match (is_shown, is_changed) {
            (_, true) => ", shown, changed",
            (true, false) => ", shown",
            (false, false) => "",
        };
        let name = div()
            .flex_1()
            .min_w_0()
            .truncate()
            .child(version.name.clone());
        let changed = is_changed.then(|| {
            let changed = div().flex_none().text_color(theme.muted);
            changed.text_size(small_font_size()).child("changed")
        });
        let line = div()
            .id(("version", index))
            .debug_selector(move || format!("version-row-{}", index + 1))
            .role(Role::ListBoxOption)
            .aria_label(format!("{}{state}", version.name))
            .aria_selected(is_shown)
            .track_focus(&handle.tab_stop(index == self.reached))
            .w_full()
            .p(px(AROUND))
            .flex()
            .items_center()
            .gap(px(AROUND))
            .rounded(theme.radius)
            .border_1()
            .border_color(transparent_black())
            .cursor_pointer()
            .when(!is_shown, |line| line.hover(|style| style.bg(theme.hover)))
            .focus(|style| style.border_color(theme.accent))
            .child(name)
            .children(changed)
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(move |list, _, window, cx| list.show(index, window, cx)));
        let acts: &[Act] = if is_changed {
            &[Act::Update, Act::Rename, Act::Delete]
        } else {
            &[Act::Rename, Act::Delete]
        };
        let is_open = index == self.reached && self.naming.is_none();
        let buttons = is_open.then(|| {
            let below = div().px(px(AROUND)).pb(px(AROUND));
            below.child(self.buttons(acts, cx))
        });
        let framed = div()
            .w_full()
            .rounded(theme.radius)
            .border_1()
            .border_color(if is_shown { theme.accent } else { theme.border })
            .when(is_shown, |framed| framed.bg(theme.accent_soft))
            .child(line)
            .children(buttons);
        Some(framed.into_any_element())
    }
}

impl Render for VersionList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut rows = Vec::new();
        let renamed = self.naming.as_ref().and_then(|naming| naming.version);
        let field = self.name_field(window, cx);
        let (mut new_name, mut other_name) = match renamed {
            Some(_) => (None, field),
            None => (field, None),
        };
        for (index, version) in self.versions.list.iter().enumerate() {
            if renamed == Some(version.id) {
                rows.extend(other_name.take());
            } else {
                rows.extend(self.row(index, version, cx));
            }
        }
        let count = self.versions.list.len();
        let list = (count > 0).then(|| {
            div()
                .id("versions")
                .role(Role::ListBox)
                .aria_label("Versions")
                .on_key_down(cx.listener(Self::step))
                .flex()
                .flex_col()
                .gap(space(6.0))
                .children(rows)
        });
        let heading = (!self.is_empty()).then(|| section(heading_for(count), cx));
        div()
            .flex()
            .flex_col()
            .gap(space(6.0))
            .children(heading)
            .children(new_name.take())
            .children(list)
    }
}

impl MainWindow {
    pub(super) fn has_versions(&self, cx: &App) -> bool {
        let view = self.view(cx).filter(|_| self.offers_revisions(cx));
        view.is_some_and(|view| {
            !Versions::of(view.read(cx).page().document())
                .list
                .is_empty()
        })
    }

    pub(super) fn offer_versions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.view(cx) else {
            return;
        };
        let versions = Versions::of(view.read(cx).page().document());
        let entries = versions.list.into_iter().map(|version| {
            let is_shown = Some(version.id) == versions.shown;
            Entry::option(version.name, Choice::Version(version.id), is_shown)
        });
        let pick = Pick {
            search: PickSearch::Letters,
            title: "Versions".into(),
            nothing_found: "No versions match",
            entries: entries.collect(),
        };
        self.open_palette(Offered::picking(pick), "", window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_counted_once_there_is_one() {
        assert_eq!(heading_for(0), "VERSIONS");
        assert_eq!(heading_for(2), "VERSIONS · 2");
    }
}
