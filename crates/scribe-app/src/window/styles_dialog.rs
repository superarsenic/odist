use super::button::button;
use super::chooser::style_in_its_look;
use super::dialogs::{Dismiss, field, heading, styled_frame};
use super::fields::{Choices, DISABLED_OPACITY, choice_field, named_choices};
use super::style_form::{StyleForm, StylePlace};
use super::toolbar::name_of_style;
use crate::editor::{EditorView, StylePreview};
use crate::files::Project;
use crate::theme::{RADIUS, SMALL_FONT_SIZE, Theme};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render, Role, ScrollHandle,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder, px,
};
use gpui_base::A11yDisabledExt;
use gpui_component::FocusTrapElement;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::scroll::ScrollableElement;
use gpui_component::select::{SelectEvent, SelectState};
use gpui_component::tooltip::Tooltip;
use scribe_core::style::{ParagraphChanges, Styles};
use scribe_core::{Id, StyleRef};

const WIDTH: f32 = 920.0;
const HEIGHT: f32 = 700.0;
const AROUND: f32 = 32.0;
const LIST_WIDTH: f32 = 236.0;
const ROW: f32 = 34.0;
const MARK: f32 = 6.0;
const BASE_WIDTH: f32 = 150.0;
pub const LONGEST_NAME: usize = 60;
const PREVIEW_HEIGHTS: [f32; 2] = [64.0, 170.0];
const PREVIEW_SHARE: f32 = 0.24;
const NAME_OF_NEW_STYLES: &str = "New style";
const LARGE_TEXT: f64 = 1.05;
const SAMPLE_OF_LARGE_TEXT: &str = "The Lighthouse at the End of the Road";
const SAMPLE: &str = "The storm had passed by morning, and the lighthouse stood quiet above the bay. She counted the waves, then the ships, and at last the days since anyone had written.";

pub struct StylesClosed;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    New,
    Delete,
    Revert,
    RevertAll,
    Undo,
    Done,
}

impl Act {
    const COUNT: usize = 6;
}

struct Bases {
    style: StyleRef,
    offered: Vec<StyleRef>,
    names: Vec<String>,
    select: Entity<SelectState<Choices>>,
    _change: Subscription,
}

pub struct StylesDialog {
    project: Entity<Project>,
    view: Option<Entity<EditorView>>,
    before: Styles,
    current: StyleRef,
    form: Entity<StyleForm>,
    preview: Entity<StylePreview>,
    name: Entity<InputState>,
    named: Option<(StyleRef, String)>,
    bases: Option<Bases>,
    container: FocusHandle,
    list: FocusHandle,
    list_scroll: ScrollHandle,
    form_scroll: ScrollHandle,
    buttons: [FocusHandle; Act::COUNT],
    restoring: Vec<FocusHandle>,
    _changes: [Subscription; 3],
}

impl EventEmitter<StylesClosed> for StylesDialog {}

impl StylesDialog {
    pub fn new(
        project: Entity<Project>,
        view: Option<Entity<EditorView>>,
        current: StyleRef,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let form = cx.new(|cx| StyleForm::new(project.clone(), StylePlace::Dialog, window, cx));
        let fonts = project.read(cx).fonts().clone();
        let name = cx.new(|cx| {
            InputState::new(window, cx).validate(|text, _| text.chars().count() <= LONGEST_NAME)
        });
        let changes = [
            cx.observe_in(&project, window, |dialog, _, window, cx| {
                dialog.follow(window, cx);
            }),
            cx.observe(&form, |dialog, _, cx| dialog.show_preview(cx)),
            cx.subscribe_in(&name, window, |dialog, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    dialog.accept_name(window, cx);
                }
            }),
        ];
        let mut dialog = Self {
            before: project.read(cx).styles().clone(),
            project,
            view,
            current,
            form,
            preview: cx.new(|_| StylePreview::new(fonts)),
            name,
            named: None,
            bases: None,
            container: cx.focus_handle(),
            list: cx.focus_handle().tab_stop(true),
            list_scroll: ScrollHandle::new(),
            form_scroll: ScrollHandle::new(),
            buttons: [(); Act::COUNT].map(|()| cx.focus_handle()),
            restoring: Vec::new(),
            _changes: changes,
        };
        dialog.follow(window, cx);
        dialog.reveal_current(cx);
        dialog
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let project = self.project.read(cx);
        let paragraphs = &project.styles().paragraphs;
        if !paragraphs.contains(self.current) {
            self.current = StyleRef::Body;
        }
        let removed = paragraphs.removed_built_ins().count();
        let name = paragraphs.name(self.current).unwrap_or_default();
        while self.restoring.len() < removed {
            self.restoring.push(cx.focus_handle());
        }
        let named = Some((self.current, name));
        if self.named != named {
            let name = named.as_ref().map(|(_, name)| name.clone());
            self.name.update(cx, |field, cx| {
                field.set_value(name.unwrap_or_default(), window, cx);
            });
            self.named = named;
        }
        let (view, current) = (self.view.clone(), self.current);
        self.form
            .update(cx, |form, cx| form.follow(view, current, window, cx));
        self.follow_bases(window, cx);
        self.show_preview(cx);
        cx.notify();
    }

    fn follow_bases(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let project = self.project.read(cx);
        let paragraphs = &project.styles().paragraphs;
        let style = self.current;
        let offered: Vec<StyleRef> = paragraphs
            .keys()
            .filter(|key| paragraphs.can_base_on(style, Some(*key)))
            .collect();
        let names: Vec<String> = offered
            .iter()
            .map(|offered| name_of_style(project, *offered))
            .collect();
        let base = paragraphs.based_on(style);
        let chosen = offered.iter().position(|offered| Some(*offered) == base);
        let chosen = chosen.unwrap_or(0);
        let shown = self.bases.as_ref().filter(|bases| {
            let shown = bases.select.read(cx).selected_value().copied();
            bases.style == style && bases.names == names && shown == Some(chosen)
        });
        if shown.is_some() {
            return;
        }
        self.bases = (!offered.is_empty()).then(|| {
            let select = named_choices(names.clone(), chosen, window, cx);
            let change = cx.subscribe(&select, |dialog, _, event, cx| {
                if let SelectEvent::Confirm(Some(index)) = event {
                    dialog.base_on(*index, cx);
                }
            });
            Bases {
                style,
                offered,
                names,
                select,
                _change: change,
            }
        });
    }

    fn base_on(&mut self, index: usize, cx: &mut Context<Self>) {
        let bases = self.bases.as_ref();
        let chosen = bases.and_then(|bases| Some((bases.style, *bases.offered.get(index)?)));
        if let Some((style, base)) = chosen {
            self.change(cx, |styles| {
                styles.paragraphs.set_based_on(style, Some(base));
            });
        }
    }

    fn show_preview(&self, cx: &mut Context<Self>) {
        let look = self.form.read(cx).shown_look(cx);
        let body = self.project.read(cx).resolved_styles();
        let is_large = look.font_size > LARGE_TEXT * body.paragraph(StyleRef::Body).font_size;
        let has_pages = !self.project.read(cx).page_setup().pageless;
        let page = self.view.as_ref().map(|view| view.read(cx).page());
        let own = page.and_then(|page| page.sample_of(self.current));
        let usual = if is_large {
            SAMPLE_OF_LARGE_TEXT
        } else {
            SAMPLE
        };
        let sample = own.as_deref().unwrap_or(usual);
        self.preview
            .update(cx, |preview, cx| preview.show(sample, &look, has_pages, cx));
    }

    fn change(&self, cx: &mut Context<Self>, change: impl FnOnce(&mut Styles)) {
        self.project
            .update(cx, |project, cx| project.change_styles(change, cx));
    }

    fn accept_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.name.read(cx).value().to_string();
        let Some((style, name)) = self.named.clone().filter(|(_, name)| *name != typed) else {
            return;
        };
        if typed.trim().is_empty() {
            self.name
                .update(cx, |field, cx| field.set_value(name, window, cx));
        } else {
            self.change(cx, |styles| {
                styles.paragraphs.rename(style, typed.trim());
            });
            self.named = None;
            self.follow(window, cx);
        }
    }

    fn accept_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.accept_name(window, cx);
        self.form.update(cx, |form, cx| form.accept_typed(cx));
    }

    fn select(&mut self, style: StyleRef, window: &mut Window, cx: &mut Context<Self>) {
        self.accept_typed(window, cx);
        self.current = style;
        self.follow(window, cx);
        self.reveal_current(cx);
    }

    fn reveal_current(&self, cx: &App) {
        let mut styles = self.project.read(cx).styles().paragraphs.keys();
        if let Some(index) = styles.position(|style| style == self.current) {
            self.list_scroll.scroll_to_item(index);
        }
    }

    fn beside(&self, is_after: bool, cx: &App) -> Option<StyleRef> {
        let styles: Vec<_> = self.project.read(cx).styles().paragraphs.keys().collect();
        let index = styles.iter().position(|style| *style == self.current)?;
        let index = if is_after {
            index + 1
        } else {
            index.checked_sub(1)?
        };
        styles.get(index).copied()
    }

    fn step(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let styles = &self.project.read(cx).styles().paragraphs;
        let next = match event.keystroke.key.as_str() {
            "down" => self.beside(true, cx),
            "up" => self.beside(false, cx),
            "home" => styles.keys().next(),
            "end" => styles.keys().last(),
            _ => return,
        };
        cx.stop_propagation();
        if let Some(next) = next {
            self.select(next, window, cx);
        }
    }

    fn is_changed(&self, style: StyleRef, cx: &App) -> bool {
        let changes = self.project.read(cx).styles().paragraphs.changes(style);
        changes.is_some_and(|changes| !changes.is_empty())
    }

    fn can(&self, act: Act, cx: &App) -> bool {
        let project = self.project.read(cx);
        let styles = project.styles();
        let is_possible = match act {
            Act::Done => return true,
            Act::New => true,
            Act::Delete => self.current != StyleRef::Body,
            Act::Revert => self.is_changed(self.current, cx),
            Act::RevertAll => {
                let mut reverted = styles.clone();
                reverted.revert_built_ins();
                reverted != *styles
            }
            Act::Undo => self.before != *styles,
        };
        is_possible && project.can_change_look()
    }

    fn act(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        self.accept_typed(window, cx);
        if !self.can(act, cx) {
            return;
        }
        let current = self.current;
        match act {
            Act::New => {
                let style = StyleRef::Custom(Id::generate());
                self.change(cx, |styles| {
                    styles
                        .paragraphs
                        .add(style, NAME_OF_NEW_STYLES, Some(current));
                });
                self.select(style, window, cx);
                self.name.update(cx, |name, cx| {
                    name.focus(window, cx);
                    name.select_all(window, cx);
                });
            }
            Act::Delete => {
                let next = self.beside(true, cx).or_else(|| self.beside(false, cx));
                self.change(cx, |styles| {
                    styles.paragraphs.remove(current);
                });
                self.current = next.unwrap_or_default();
            }
            Act::Revert => self.change(cx, |styles| {
                styles
                    .paragraphs
                    .set_changes(current, ParagraphChanges::default());
            }),
            Act::RevertAll => self.change(cx, Styles::revert_built_ins),
            Act::Undo => {
                let before = self.before.clone();
                self.change(cx, |styles| *styles = before);
            }
            Act::Done => return cx.emit(StylesClosed),
        }
        self.follow(window, cx);
        self.reveal_current(cx);
        if !self.can(act, cx) {
            window.focus(&self.list, cx);
        }
    }

    fn restore(&mut self, style: StyleRef, window: &mut Window, cx: &mut Context<Self>) {
        self.change(cx, |styles| {
            styles.paragraphs.restore(style);
        });
        self.select(style, window, cx);
        window.focus(&self.list, cx);
    }

    fn button(
        &self,
        act: Act,
        label: &'static str,
        hint: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_enabled = self.can(act, cx);
        let focus = &self.buttons[act as usize];
        let shown = button(label, label, focus, cx)
            .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx));
        if is_enabled {
            shown
                .on_click(cx.listener(move |dialog, _, window, cx| dialog.act(act, window, cx)))
                .a11y_disabled(false)
                .into_any_element()
        } else {
            let focus = focus.clone().tab_stop(false);
            shown
                .track_focus(&focus)
                .opacity(DISABLED_OPACITY)
                .a11y_disabled(true)
                .into_any_element()
        }
    }

    fn rows(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = Theme::of(cx);
        let is_focused = self.list.is_focused(window);
        let project = self.project.read(cx);
        let styles = project.resolved_styles();
        let body = styles.paragraph(StyleRef::Body).font_size;
        let shown: Vec<_> = project
            .styles()
            .paragraphs
            .keys()
            .map(|style| {
                let name = SharedString::from(name_of_style(project, style));
                let look = styles.paragraph(style);
                (style, name.clone(), style_in_its_look(look, body, name))
            })
            .collect();
        let mut rows = Vec::new();
        for (index, (style, name, face)) in shown.into_iter().enumerate() {
            let is_current = style == self.current;
            let is_marked = !matches!(style, StyleRef::Custom(_)) && self.is_changed(style, cx);
            let (selector, mark) = (name.clone(), name.clone());
            let row = div()
                .id(("style", index))
                .debug_selector(move || format!("style-row-{selector}"))
                .role(Role::ListBoxOption)
                .aria_label(name)
                .aria_selected(is_current)
                .when(
                    is_current,
                    StatefulInteractiveElement::aria_active_descendant,
                )
                .flex_none()
                .min_h(px(ROW))
                .px(px(9.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(6.0))
                .rounded(RADIUS)
                .border_1()
                .border_color(if is_current && is_focused {
                    theme.accent
                } else {
                    theme.border.opacity(0.0)
                })
                .map(|row| {
                    if is_current {
                        row.bg(theme.accent_soft)
                    } else {
                        row.hover(|style| style.bg(theme.hover))
                    }
                })
                .child(face)
                .when(is_marked, |row| {
                    row.child(
                        div()
                            .debug_selector(move || format!("changed-style-{mark}"))
                            .flex_none()
                            .size(px(MARK))
                            .rounded(px(MARK / 2.0))
                            .bg(theme.accent),
                    )
                })
                .on_click(
                    cx.listener(move |dialog, _, window, cx| dialog.select(style, window, cx)),
                );
            rows.push(row.into_any_element());
        }
        rows
    }

    fn left_side(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let list = div()
            .id("styles")
            .role(Role::ListBox)
            .aria_label("Paragraph styles")
            .track_focus(&self.list)
            .on_key_down(cx.listener(Self::step))
            .size_full()
            .track_scroll(&self.list_scroll)
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .children(self.rows(window, cx));
        let project = self.project.read(cx);
        let removed: Vec<_> = project
            .styles()
            .paragraphs
            .removed_built_ins()
            .map(|style| (style, name_of_style(project, style)))
            .collect();
        let can_restore = project.can_change_look();
        let mut restoring = Vec::new();
        for (index, (style, name)) in removed.into_iter().enumerate() {
            let label = format!("Restore {name}");
            let Some(focus) = self.restoring.get(index).filter(|_| can_restore) else {
                continue;
            };
            let restore = button(("restore", index), label, focus, cx)
                .text_size(SMALL_FONT_SIZE)
                .on_click(
                    cx.listener(move |dialog, _, window, cx| dialog.restore(style, window, cx)),
                )
                .a11y_disabled(false);
            restoring.push(restore);
        }
        let current = name_of_style(self.project.read(cx), self.current);
        let new = format!("Add a style based on {current}");
        let delete = format!(
            "Delete {current}. Paragraphs using it keep their text and look like body text."
        );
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
            .child(heading("Styles"))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(list)
                    .vertical_scrollbar(&self.list_scroll),
            )
            .when(!restoring.is_empty(), |side| {
                side.child(div().flex().flex_wrap().gap(px(4.0)).children(restoring))
            })
            .child(
                div()
                    .flex()
                    .gap(px(4.0))
                    .child(self.button(Act::New, "New", new, cx))
                    .child(self.button(Act::Delete, "Delete", delete, cx)),
            )
            .into_any_element()
    }

    fn title_row(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let is_own = matches!(self.current, StyleRef::Custom(_));
        let is_enabled = self.project.read(cx).can_change_look();
        let hint = if is_own {
            "Look like the style it is based on again"
        } else {
            "Undo every change to this style"
        };
        let title = if is_own {
            let input = Input::new(&self.name)
                .aria_label("Style name")
                .disabled(!is_enabled);
            field(&self.name, input, window, cx)
                .debug_selector(|| "style-name".into())
                .into_any_element()
        } else {
            let name = name_of_style(self.project.read(cx), self.current);
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(heading(name))
                .into_any_element()
        };
        let base = self.bases.as_ref().map(|bases| {
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(div().text_color(Theme::of(cx).muted).child("Based on"))
                .child(div().w(px(BASE_WIDTH)).child(choice_field(
                    &bases.select,
                    "styles-",
                    "Based on",
                    is_enabled,
                    cx,
                )))
        });
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(title)
            .children(base)
            .child(self.button(Act::Revert, "Revert to default", hint.into(), cx))
            .into_any_element()
    }

    fn right_side(&self, height: f32, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::of(cx);
        let [least, most] = PREVIEW_HEIGHTS;
        let preview = div()
            .flex_none()
            .h(px((height * PREVIEW_SHARE).clamp(least, most)))
            .rounded(RADIUS)
            .border_1()
            .border_color(theme.border)
            .overflow_hidden()
            .child(self.preview.clone());
        let form = div()
            .id("styles-form")
            .debug_selector(|| "styles-form".into())
            .size_full()
            .track_scroll(&self.form_scroll)
            .overflow_y_scroll()
            .child(self.form.clone());
        let form = div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(form)
            .vertical_scrollbar(&self.form_scroll);
        let all = "Restore every built-in style. Your own styles are kept.";
        let undo = "Go back to how the styles were when this window opened";
        let bottom = div()
            .flex_none()
            .flex()
            .gap(px(6.0))
            .child(self.button(Act::RevertAll, "Revert all styles", all.into(), cx))
            .child(self.button(Act::Undo, "Undo changes", undo.into(), cx))
            .child(div().flex_1())
            .child(self.button(
                Act::Done,
                "Done",
                "Keep the changes and close  (Esc)".into(),
                cx,
            ));
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .p(px(14.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(self.title_row(window, cx))
            .child(preview)
            .child(form)
            .child(bottom)
            .into_any_element()
    }
}

impl Focusable for StylesDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.list.clone()
    }
}

impl Render for StylesDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let room = window.viewport_size();
        let width = (f32::from(room.width) - AROUND).min(WIDTH);
        let height = (f32::from(room.height) - AROUND).min(HEIGHT);
        styled_frame(width, cx)
            .role(Role::Dialog)
            .aria_label("Styles")
            .debug_selector(|| "styles-dialog".into())
            .h(px(height))
            .flex()
            .on_action(cx.listener(|dialog, _: &Dismiss, window, cx| {
                dialog.act(Act::Done, window, cx);
            }))
            .child(self.left_side(window, cx))
            .child(self.right_side(height, window, cx))
            .focus_trap("styles-dialog", &self.container)
    }
}
