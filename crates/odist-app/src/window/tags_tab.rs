use super::dialogs::field;
use super::fields::section;
use super::tag_index::TagIndex;
use crate::editor::{EditorView, Page};
use crate::theme::{Theme, font_size, px, small_font_size, space};
use gpui::{
    AnyElement, App, AppContext, Context, Div, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, KeyBinding, KeyDownEvent, MouseButton, ParentElement, Render,
    Role, StatefulInteractiveElement, Styled, Subscription, Window, actions, div,
    prelude::FluentBuilder, transparent_black,
};
use gpui_component::input::{Input, InputEvent, InputState};
use odist_core::edit::{give_tags, taggable_at};
use odist_core::{Attributes, Id, TagCount, given_tags, tag_key, tag_name};
use std::sync::Arc;

actions!(tags, [LeaveTagName]);

const CONTEXT: &str = "OdistTagName";
const PADDING_OF_ROW: f32 = 8.0;
const EXAMPLE: &str = "#tag #tag";
const NOTHING: &str = "No tags";

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", LeaveTagName, Some(CONTEXT))]);
}

pub enum TagAsked {
    Find(Arc<str>),
    Rename { former: Arc<str>, name: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Holder {
    Chapter,
    Place,
}

struct TagField {
    typed: Entity<InputState>,
    shown: Vec<String>,
    is_wrong: bool,
    _typing: Subscription,
}

impl TagField {
    fn new(holder: Holder, window: &mut Window, cx: &mut Context<TagsTab>) -> Self {
        let typed = cx.new(|cx| InputState::new(window, cx).placeholder(EXAMPLE));
        let typing = cx.subscribe_in(&typed, window, move |tab, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                tab.accept(holder, window, cx);
            }
        });
        Self {
            typed,
            shown: Vec::new(),
            is_wrong: false,
            _typing: typing,
        }
    }

    fn show(&mut self, names: Vec<String>, window: &mut Window, cx: &mut Context<TagsTab>) {
        let text = written(&names);
        self.shown = names;
        self.is_wrong = false;
        self.typed
            .update(cx, |typed, cx| typed.set_value(text, window, cx));
    }
}

struct Renaming {
    former: Arc<str>,
    typed: Entity<InputState>,
    is_wrong: bool,
    _typing: Subscription,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Target {
    document: Id,
    node: Id,
    kind: &'static str,
}

impl Target {
    fn of(page: &Page) -> Option<Self> {
        let document = page.document();
        let node = taggable_at(document, page.selection())?;
        let level = page.styles().built_in_base(node.style).heading_level();
        Some(Self {
            document: document.id(),
            node: node.id,
            kind: match (node.is_framed(), level) {
                (true, _) => "BLOCK",
                (false, 0) => "PARAGRAPH",
                (false, _) => "HEADING",
            },
        })
    }
}

pub struct TagsTab {
    index: Entity<TagIndex>,
    view: Option<Entity<EditorView>>,
    target: Option<Target>,
    chapter: TagField,
    place: TagField,
    rows: Vec<FocusHandle>,
    reached: usize,
    renaming: Option<Renaming>,
    _index_changes: Subscription,
}

impl EventEmitter<TagAsked> for TagsTab {}

fn written(names: &[String]) -> String {
    let names: Vec<String> = names.iter().map(|name| format!("#{name}")).collect();
    names.join(" ")
}

fn names_in(typed: &str) -> Option<Vec<String>> {
    let words = typed.split(|letter: char| letter.is_whitespace() || letter == ',');
    let words = words.filter(|word| !word.is_empty());
    let mut names: Vec<String> = Vec::new();
    for word in words {
        let name = tag_name(word)?;
        if names.iter().all(|known| tag_key(known) != tag_key(name)) {
            names.push(name.to_owned());
        }
    }
    Some(names)
}

fn owned(attributes: &Attributes) -> Vec<String> {
    let names = given_tags(attributes).into_iter();
    names.map(ToOwned::to_owned).collect()
}

impl TagsTab {
    pub fn new(index: Entity<TagIndex>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let changes = cx.observe(&index, |tab, _, cx| tab.list_changed(cx));
        let mut tab = Self {
            index,
            view: None,
            target: None,
            chapter: TagField::new(Holder::Chapter, window, cx),
            place: TagField::new(Holder::Place, window, cx),
            rows: Vec::new(),
            reached: 0,
            renaming: None,
            _index_changes: changes,
        };
        tab.list_changed(cx);
        tab
    }

    fn list_changed(&mut self, cx: &mut Context<Self>) {
        let count = self.index.read(cx).all().len();
        self.rows.resize_with(count, || cx.focus_handle());
        self.reached = self.reached.min(count.saturating_sub(1));
        cx.notify();
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        match self.rows.get(self.reached) {
            Some(row) => window.focus(row, cx),
            None => window.focus(&self.chapter.typed.focus_handle(cx), cx),
        }
    }

    pub fn follow(
        &mut self,
        view: Option<Entity<EditorView>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let page = view.as_ref().map(|view| view.read(cx).page());
        let target = page.and_then(Target::of);
        let of_chapter = page.map_or_else(Vec::new, |page| owned(page.document().details()));
        let of_place = page.zip(target).and_then(|(page, target)| {
            let node = page.document().node(target.node)?;
            Some(owned(&node.attributes))
        });
        let of_place = of_place.unwrap_or_default();
        let is_other_place = self.target != target;
        let document = |target: Option<Target>| target.map(|target| target.document);
        let is_other_chapter = self.view != view || document(self.target) != document(target);
        if is_other_chapter || self.chapter.shown != of_chapter {
            self.chapter.show(of_chapter, window, cx);
            cx.notify();
        }
        if is_other_chapter || is_other_place || self.place.shown != of_place {
            self.place.show(of_place, window, cx);
            cx.notify();
        }
        self.target = target;
        self.view = view;
    }

    pub fn accept_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.accept(Holder::Chapter, window, cx);
        self.accept(Holder::Place, window, cx);
    }

    fn accept(&mut self, holder: Holder, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(view), Some(target)) = (self.view.clone(), self.target) else {
            return;
        };
        let (field, node) = match holder {
            Holder::Chapter => (&mut self.chapter, None),
            Holder::Place => (&mut self.place, Some(target.node)),
        };
        let names = names_in(&field.typed.read(cx).value());
        field.is_wrong = names.is_none();
        cx.notify();
        let Some(names) = names else {
            return;
        };
        if names == field.shown {
            return;
        }
        field.shown.clone_from(&names);
        view.update(cx, |view, cx| {
            view.accept_composition(window, cx);
            let page = view.page();
            let is_there = page.document().id() == target.document
                && node.is_none_or(|node| page.document().node(node).is_some());
            if is_there {
                let names: Vec<&str> = names.iter().map(String::as_str).collect();
                let edit = give_tags(page.document(), page.selection(), node, &names);
                view.commit(edit, window, cx);
            }
        });
    }

    fn start_renaming(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tag) = self.index.read(cx).all().get(index).cloned() else {
            return;
        };
        self.reached = index;
        let typed = cx.new(|cx| InputState::new(window, cx).default_value(tag.name.to_string()));
        typed.update(cx, |typed, cx| {
            typed.focus(window, cx);
            typed.select_all(window, cx);
        });
        let typing = cx.subscribe_in(&typed, window, |tab, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                tab.rename(window, cx);
            }
        });
        self.renaming = Some(Renaming {
            former: tag.name,
            typed,
            is_wrong: false,
            _typing: typing,
        });
        cx.notify();
    }

    fn rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(renaming) = &mut self.renaming else {
            return;
        };
        let typed = renaming.typed.read(cx).value();
        let Some(name) = tag_name(&typed) else {
            renaming.is_wrong = true;
            cx.notify();
            return;
        };
        if *name != *renaming.former {
            cx.emit(TagAsked::Rename {
                former: Arc::clone(&renaming.former),
                name: name.to_owned(),
            });
        }
        self.leave_name(window, cx);
    }

    fn leave_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.renaming.take().is_some() {
            self.focus(window, cx);
            cx.notify();
        }
    }

    fn find(&mut self, index: usize, cx: &mut Context<Self>) {
        self.reached = index;
        if let Some(tag) = self.index.read(cx).all().get(index) {
            let name = Arc::clone(&tag.name);
            cx.emit(TagAsked::Find(name));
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
            "f2" => {
                cx.stop_propagation();
                self.start_renaming(self.reached, window, cx);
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

    fn typed_tags(
        &self,
        holder: Holder,
        selector: &'static str,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let (shown, label) = match holder {
            Holder::Chapter => (&self.chapter, "Tags of the chapter".to_owned()),
            Holder::Place => {
                let kind = self.target.map_or("PARAGRAPH", |target| target.kind);
                (&self.place, format!("Tags of the {}", kind.to_lowercase()))
            }
        };
        let input = Input::new(&shown.typed)
            .aria_label(label)
            .disabled(self.target.is_none());
        let failed = Theme::of(cx).failed;
        div().flex().debug_selector(move || selector.into()).child(
            field(&shown.typed, input, window, cx)
                .min_w_0()
                .when(shown.is_wrong, |field| field.border_color(failed)),
        )
    }

    fn name_field(&self, renaming: &Renaming, window: &Window, cx: &Context<Self>) -> AnyElement {
        let label = format!("New name of #{}", renaming.former);
        let input = Input::new(&renaming.typed).aria_label(label);
        let failed = Theme::of(cx).failed;
        div()
            .key_context(CONTEXT)
            .debug_selector(|| "tag-name".into())
            .on_action(cx.listener(|tab, _: &LeaveTagName, window, cx| {
                tab.leave_name(window, cx);
            }))
            .flex()
            .child(
                field(&renaming.typed, input, window, cx)
                    .min_w_0()
                    .when(renaming.is_wrong, |field| field.border_color(failed)),
            )
            .into_any_element()
    }

    fn row(&self, index: usize, tag: &TagCount, cx: &Context<Self>) -> Option<AnyElement> {
        let theme = Theme::of(cx);
        let handle = self.rows.get(index)?.clone();
        let rename = div()
            .id(("rename-tag", index))
            .debug_selector(move || format!("rename-tag-{}", index + 1))
            .role(Role::Button)
            .aria_label(format!("Rename #{}", tag.name))
            .flex_none()
            .px(px(4.0))
            .rounded(theme.radius)
            .text_size(small_font_size())
            .text_color(theme.muted)
            .hover(|style| style.bg(theme.pressed).text_color(theme.text))
            .child("Rename")
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(move |tab, _, window, cx| {
                cx.stop_propagation();
                tab.start_renaming(index, window, cx);
            }));
        let row = div()
            .id(("tag", index))
            .debug_selector(move || format!("tag-row-{}", index + 1))
            .role(Role::ListBoxOption)
            .aria_label(format!("#{}, {}", tag.name, tag.count))
            .track_focus(&handle.tab_stop(index == self.reached))
            .w_full()
            .px(px(PADDING_OF_ROW))
            .py(px(4.0))
            .flex()
            .items_center()
            .gap(space(8.0))
            .rounded(theme.radius)
            .border_1()
            .border_color(transparent_black())
            .cursor_pointer()
            .hover(|style| style.bg(theme.hover))
            .focus(|style| style.border_color(theme.accent))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(format!("#{}", tag.name)),
            )
            .child(rename)
            .child(
                div()
                    .flex_none()
                    .text_color(theme.muted)
                    .child(tag.count.to_string()),
            )
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(move |tab, _, _, cx| tab.find(index, cx)));
        Some(row.into_any_element())
    }
}

impl Render for TagsTab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let all = Arc::clone(self.index.read(cx).all());
        let mut rows = Vec::new();
        for (index, tag) in all.iter().enumerate() {
            let renaming = self.renaming.as_ref();
            match renaming.filter(|renaming| renaming.former == tag.name) {
                Some(renaming) => rows.push(self.name_field(renaming, window, cx)),
                None => rows.extend(self.row(index, tag, cx)),
            }
        }
        let list = div()
            .id("tags")
            .role(Role::ListBox)
            .aria_label("Tags")
            .on_key_down(cx.listener(Self::step))
            .flex()
            .flex_col()
            .gap(space(2.0))
            .children(rows);
        let muted = Theme::of(cx).muted;
        let kind = self.target.map_or("PARAGRAPH", |target| target.kind);
        let title = match all.len() {
            0 => "ALL TAGS".to_owned(),
            count => format!("ALL TAGS · {count}"),
        };
        div()
            .flex()
            .flex_col()
            .gap(space(8.0))
            .text_size(font_size())
            .child(section("CHAPTER", cx))
            .child(self.typed_tags(Holder::Chapter, "tags-of-chapter", window, cx))
            .child(section(kind, cx))
            .child(self.typed_tags(Holder::Place, "tags-of-place", window, cx))
            .child(section(title, cx))
            .map(|tab| match all.is_empty() {
                true => tab.child(div().text_color(muted).child(NOTHING)),
                false => tab.child(list),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_tags_are_read_with_or_without_the_sign() {
        let names = names_in("#Plot, war  #war");
        assert_eq!(names, Some(vec!["Plot".to_owned(), "war".to_owned()]));
        assert_eq!(names_in(" "), Some(Vec::new()));
        assert_eq!(names_in("#one 2nd"), None);
        assert_eq!(written(&["a".to_owned(), "b".to_owned()]), "#a #b");
    }
}
