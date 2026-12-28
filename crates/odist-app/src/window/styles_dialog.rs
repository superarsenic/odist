use super::box_choices::BoxColor;
use super::box_form::BoxForm;
use super::button::button;
use super::character_choices::words_in_their_look;
use super::character_form::CharacterForm;
use super::chooser::style_in_its_look;
use super::dialogs::{Dismiss, field, heading, styled_frame};
use super::fields::{Choices, DISABLED_OPACITY, choice_field, named_choices};
use super::paragraph_fields::switch_button;
use super::shortcut_field::ShortcutField;
use super::style_form::{StyleForm, StylePlace};
use super::style_key::{StyleKey, StyleTab};
use crate::editor::{EditorView, Sample, StylePreview, StyledWords};
use crate::files::Project;
use crate::platform::room_in;
use crate::theme::px;
use crate::theme::{Theme, small_font_size};
use crate::theme::{in_units, row_height, space};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render, Role, ScrollHandle,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder,
};
use gpui_base::A11yDisabledExt;
use gpui_component::FocusTrapElement;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::scroll::ScrollableElement;
use gpui_component::select::{SelectEvent, SelectState};
use gpui_component::tooltip::Tooltip;
use odist_core::style::{BoxEdge, BoxLook, Styles};
use odist_core::{Id, StyleRef};

const WIDTH: f32 = 920.0;
const HEIGHT: f32 = 740.0;
const AROUND: f32 = 32.0;
const LIST_WIDTH: f32 = 236.0;
const ROW: f32 = 34.0;
const MARK: f32 = 6.0;
const BASE_WIDTH: f32 = 150.0;
const SHORTCUT_OF_STYLE: &str = "Click, then press the keys that apply this style";
pub const LONGEST_NAME: usize = 60;
const PREVIEW_HEIGHTS: [f32; 2] = [64.0, 170.0];
const PREVIEW_SHARE: f32 = 0.24;
const NAME_OF_NEW_STYLES: &str = "New style";
const NAME_OF_NEW_CHARACTER_STYLES: &str = "New character style";
const NAME_OF_NEW_BOX_STYLES: &str = "New box style";
const SWATCH_OF_A_BOX: f32 = 14.0;
const EDGE_OF_A_BOX: f32 = 3.0;
const SAMPLE_IN_A_BOX: &str =
    "The storm had passed by morning, and the harbour lay quiet below the hill.";
const WORDS_IN_THE_SAMPLE: &str = "the harbour lay quiet";
const NO_BASE: &str = "None";
const LARGE_TEXT: f64 = 1.05;
const SAMPLE_OF_LARGE_TEXT: &str = "The House at the End of the Road";
const SAMPLE: &str = "The storm had passed by morning, and the harbour lay quiet below the hill. She counted the waves, then the ships, and at last the days since anyone had written.";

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
    style: StyleKey,
    offered: Vec<Option<StyleKey>>,
    names: Vec<String>,
    select: Entity<SelectState<Choices>>,
    _change: Subscription,
}

pub struct StylesDialog {
    project: Entity<Project>,
    view: Option<Entity<EditorView>>,
    before: Styles,
    current: StyleKey,
    form: Entity<StyleForm>,
    character_form: Entity<CharacterForm>,
    box_form: Entity<BoxForm>,
    shortcut: Entity<ShortcutField>,
    preview: Entity<StylePreview>,
    name: Entity<InputState>,
    named: Option<(StyleKey, String)>,
    bases: Option<Bases>,
    container: FocusHandle,
    list: FocusHandle,
    list_scroll: ScrollHandle,
    form_scroll: ScrollHandle,
    buttons: [FocusHandle; Act::COUNT],
    restoring: Vec<FocusHandle>,
    _changes: [Subscription; 5],
}

impl EventEmitter<StylesClosed> for StylesDialog {}

impl StylesDialog {
    pub fn new(
        project: Entity<Project>,
        view: Option<Entity<EditorView>>,
        current: StyleKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let form = cx.new(|cx| StyleForm::new(project.clone(), StylePlace::Dialog, window, cx));
        let character_form = cx.new(|cx| CharacterForm::new(project.clone(), window, cx));
        let box_form = cx.new(|cx| BoxForm::new(project.clone(), window, cx));
        let shortcut =
            cx.new(|cx| ShortcutField::new(project.clone(), SHORTCUT_OF_STYLE, window, cx));
        let fonts = project.read(cx).fonts().clone();
        let name = cx.new(|cx| {
            InputState::new(window, cx).validate(|text, _| text.chars().count() <= LONGEST_NAME)
        });
        let changes = [
            cx.observe_in(&project, window, |dialog, _, window, cx| {
                dialog.follow(window, cx);
            }),
            cx.observe(&form, |dialog, _, cx| dialog.show_preview(cx)),
            cx.observe(&character_form, |dialog, _, cx| dialog.show_preview(cx)),
            cx.observe(&box_form, |dialog, _, cx| dialog.show_preview(cx)),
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
            character_form,
            box_form,
            shortcut,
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
        let styles = project.styles();
        if !self.current.is_in(styles) {
            self.current = self.current.tab().usual(styles);
        }
        let removed = self.current.tab().removed(styles).len();
        let name = self.current.name(styles);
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
        let command = self.current.command();
        self.shortcut
            .update(cx, |shortcut, cx| shortcut.follow(command, cx));
        let view = self.view.clone();
        match self.current {
            StyleKey::Paragraph(style) => self
                .form
                .update(cx, |form, cx| form.follow(view, style, window, cx)),
            StyleKey::Character(style) => self
                .character_form
                .update(cx, |form, cx| form.follow(view, style, window, cx)),
            StyleKey::Box(style) => self
                .box_form
                .update(cx, |form, cx| form.follow(view, style, window, cx)),
        }
        self.follow_bases(window, cx);
        self.show_preview(cx);
        cx.notify();
    }

    fn follow_bases(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let project = self.project.read(cx);
        let styles = project.styles();
        let style = self.current;
        let offered = style.offered_bases(styles);
        let name_of = |base: &Option<StyleKey>| {
            base.map_or_else(|| NO_BASE.to_owned(), |base| base.title(project))
        };
        let names: Vec<String> = offered.iter().map(name_of).collect();
        let base = style.base(styles);
        let chosen = offered.iter().position(|offered| *offered == base);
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
                style.set_base(styles, base);
            });
        }
    }

    fn show_preview(&self, cx: &mut Context<Self>) {
        let project = self.project.read(cx);
        let has_pages = !project.page_setup().pageless;
        let body = project.resolved_styles().paragraph(StyleRef::Body);
        let style = match self.current {
            StyleKey::Paragraph(style) => style,
            StyleKey::Character(style) => {
                let mut styles = project.styles().characters.clone();
                styles.set_look(style, &self.character_form.read(cx).shown_look(cx));
                let before = SAMPLE.split(WORDS_IN_THE_SAMPLE).next();
                let sample = Sample {
                    text: SAMPLE,
                    look: &body.clone(),
                    boxed: None,
                    words: Some(StyledWords {
                        before: before.map_or(0, |before| before.chars().count()),
                        count: WORDS_IN_THE_SAMPLE.chars().count(),
                        style,
                        styles,
                    }),
                };
                self.preview
                    .update(cx, |preview, cx| preview.show(sample, has_pages, cx));
                return;
            }
            StyleKey::Box(style) => {
                let mut boxes = project.styles().boxes.clone();
                boxes.set_look(style, &self.box_form.read(cx).shown_look(cx));
                let sample = Sample {
                    text: SAMPLE_IN_A_BOX,
                    look: &body.clone(),
                    boxed: Some((style, boxes)),
                    words: None,
                };
                self.preview
                    .update(cx, |preview, cx| preview.show(sample, has_pages, cx));
                return;
            }
        };
        let look = self.form.read(cx).shown_look(cx);
        let is_large = look.font_size > LARGE_TEXT * body.font_size;
        let page = self.view.as_ref().map(|view| view.read(cx).page());
        let own = page.and_then(|page| page.sample_of(style));
        let usual = if is_large {
            SAMPLE_OF_LARGE_TEXT
        } else {
            SAMPLE
        };
        let sample = Sample {
            text: own.as_deref().unwrap_or(usual),
            look: &look,
            boxed: None,
            words: None,
        };
        self.preview
            .update(cx, |preview, cx| preview.show(sample, has_pages, cx));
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
                style.rename(styles, typed.trim());
            });
            self.named = None;
            self.follow(window, cx);
        }
    }

    fn accept_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.accept_name(window, cx);
        match self.current {
            StyleKey::Paragraph(_) => self.form.update(cx, |form, cx| form.accept_typed(cx)),
            StyleKey::Character(_) => {
                self.character_form
                    .update(cx, |form, cx| form.accept_typed(cx));
            }
            StyleKey::Box(_) => self.box_form.update(cx, |form, cx| form.accept_typed(cx)),
        }
    }

    fn show_tab(&mut self, tab: StyleTab, window: &mut Window, cx: &mut Context<Self>) {
        if self.current.tab() != tab {
            let usual = tab.usual(self.project.read(cx).styles());
            self.select(usual, window, cx);
            self.form_scroll.set_offset(gpui::Point::default());
        }
    }

    fn select(&mut self, style: StyleKey, window: &mut Window, cx: &mut Context<Self>) {
        self.accept_typed(window, cx);
        self.current = style;
        self.follow(window, cx);
        self.reveal_current(cx);
    }

    fn keys(&self, cx: &App) -> Vec<StyleKey> {
        self.current.tab().keys(self.project.read(cx).styles())
    }

    fn reveal_current(&self, cx: &App) {
        let styles = self.keys(cx);
        if let Some(index) = styles.iter().position(|style| *style == self.current) {
            self.list_scroll.scroll_to_item(index);
        }
    }

    fn beside(&self, is_after: bool, cx: &App) -> Option<StyleKey> {
        let styles = self.keys(cx);
        let index = styles.iter().position(|style| *style == self.current)?;
        let index = if is_after {
            index + 1
        } else {
            index.checked_sub(1)?
        };
        styles.get(index).copied()
    }

    fn step(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let next = match event.keystroke.key.as_str() {
            "down" => self.beside(true, cx),
            "up" => self.beside(false, cx),
            "home" => self.keys(cx).first().copied(),
            "end" => self.keys(cx).last().copied(),
            _ => return,
        };
        cx.stop_propagation();
        if let Some(next) = next {
            self.select(next, window, cx);
        }
    }

    fn is_changed(&self, style: StyleKey, cx: &App) -> bool {
        style.is_changed(self.project.read(cx).styles())
    }

    fn can(&self, act: Act, cx: &App) -> bool {
        let project = self.project.read(cx);
        let styles = project.styles();
        let is_possible = match act {
            Act::Done => return true,
            Act::New => true,
            Act::Delete => self.current.can_be_removed(styles),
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
                let tab = current.tab();
                let style = tab.own(Id::generate());
                let name = match tab {
                    StyleTab::Paragraph => NAME_OF_NEW_STYLES,
                    StyleTab::Character => NAME_OF_NEW_CHARACTER_STYLES,
                    StyleTab::Box => NAME_OF_NEW_BOX_STYLES,
                };
                self.change(cx, |styles| {
                    style.add(styles, name, current);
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
                    current.remove(styles);
                });
                self.current = next.unwrap_or(current);
            }
            Act::Revert => self.change(cx, |styles| {
                current.revert(styles);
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

    fn restore(&mut self, style: StyleKey, window: &mut Window, cx: &mut Context<Self>) {
        self.change(cx, |styles| {
            style.restore(styles);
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
        let has_pages = !project.page_setup().pageless;
        let shown: Vec<_> = self
            .keys(cx)
            .into_iter()
            .map(|style| {
                let name = SharedString::from(style.title(project));
                let face = match style {
                    StyleKey::Paragraph(key) => {
                        style_in_its_look(styles.paragraph(key), body, name.clone())
                    }
                    StyleKey::Character(key) => {
                        let look = project.styles().characters.look(key);
                        let look = look.unwrap_or_default();
                        words_in_their_look(&look, has_pages, name.clone(), cx)
                    }
                    StyleKey::Box(key) => {
                        let look = project.styles().boxes.look(key);
                        let look = look.unwrap_or_else(BoxLook::usual);
                        box_in_its_look(&look, has_pages, name.clone(), cx)
                    }
                };
                (style, name, face)
            })
            .collect();
        let mut rows = Vec::new();
        for (index, (style, name, face)) in shown.into_iter().enumerate() {
            let is_current = style == self.current;
            let is_marked = !style.is_own() && self.is_changed(style, cx);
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
                .min_h(px(row_height(ROW)))
                .px(px(9.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(space(6.0))
                .rounded(theme.radius)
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

    fn tabs(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut tabs = Vec::new();
        for tab in StyleTab::ALL {
            let is_shown = self.current.tab() == tab;
            let id = format!("styles-tab-{}", tab.title());
            let shown = switch_button(id, tab.hint().into(), is_shown, cx)
                .role(Role::Tab)
                .aria_label(tab.title())
                .aria_selected(is_shown)
                .flex_auto()
                .px(px(8.0))
                .child(tab.title())
                .on_click(cx.listener(move |dialog, _, window, cx| {
                    dialog.show_tab(tab, window, cx);
                }))
                .a11y_disabled(false);
            tabs.push(shown);
        }
        div()
            .id("styles-tabs")
            .role(Role::TabList)
            .aria_label("Kind of style")
            .flex_none()
            .flex()
            .gap(px(4.0))
            .children(tabs)
            .into_any_element()
    }

    fn left_side(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let list = div()
            .id("styles")
            .role(Role::ListBox)
            .aria_label(self.current.tab().name_of_list())
            .track_focus(&self.list)
            .on_key_down(cx.listener(Self::step))
            .size_full()
            .track_scroll(&self.list_scroll)
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .children(self.rows(window, cx));
        let project = self.project.read(cx);
        let removed = self.current.tab().removed(project.styles()).into_iter();
        let removed: Vec<_> = removed.map(|style| (style, style.title(project))).collect();
        let can_restore = project.can_change_look();
        let mut restoring = Vec::new();
        for (index, (style, name)) in removed.into_iter().enumerate() {
            let label = format!("Restore {name}");
            let Some(focus) = self.restoring.get(index).filter(|_| can_restore) else {
                continue;
            };
            let restore = button(("restore", index), label, focus, cx)
                .text_size(small_font_size())
                .on_click(
                    cx.listener(move |dialog, _, window, cx| dialog.restore(style, window, cx)),
                )
                .a11y_disabled(false);
            restoring.push(restore);
        }
        let current = self.current.title(self.project.read(cx));
        let new = format!("Add a style based on {current}");
        let effect = match self.current.tab() {
            StyleTab::Paragraph => "Paragraphs using it keep their text and look like body text.",
            StyleTab::Character => "Text using it stays and looks like the rest of its paragraph.",
            StyleTab::Box => "Boxes using it keep their text and look like Note.",
        };
        let delete = format!("Delete {current}. {effect}");
        div()
            .flex_none()
            .w(px(LIST_WIDTH))
            .h_full()
            .p(space(14.0))
            .flex()
            .flex_col()
            .gap(space(8.0))
            .border_r_1()
            .border_color(Theme::of(cx).border)
            .child(heading("Styles"))
            .child(self.tabs(cx))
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
        let is_own = self.current.is_own();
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
            let name = self.current.title(self.project.read(cx));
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
                .gap(space(8.0))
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
            .gap(space(10.0))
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
            .rounded(theme.radius)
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
            .child(match self.current {
                StyleKey::Paragraph(_) => self.form.clone().into_any_element(),
                StyleKey::Character(_) => self.character_form.clone().into_any_element(),
                StyleKey::Box(_) => self.box_form.clone().into_any_element(),
            });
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
            .gap(space(6.0))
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
            .p(space(14.0))
            .flex()
            .flex_col()
            .gap(space(10.0))
            .child(self.title_row(window, cx))
            .children(
                self.current
                    .is_applied_by_hand()
                    .then(|| self.shortcut.clone()),
            )
            .child(preview)
            .child(form)
            .child(bottom)
            .into_any_element()
    }
}

fn box_in_its_look(look: &BoxLook, has_pages: bool, name: SharedString, cx: &App) -> AnyElement {
    let on_page = |color: BoxColor| {
        let choice = color.of(look);
        choice.map(|choice| color.on_page(choice, has_pages, cx))
    };
    let edge = on_page(BoxColor::Edge).unwrap_or(Theme::of(cx).text);
    let swatch = div()
        .flex_none()
        .size(px(SWATCH_OF_A_BOX))
        .rounded(px(2.0))
        .border_color(edge)
        .when_some(on_page(BoxColor::Background), Styled::bg)
        .map(|swatch| match look.edge {
            BoxEdge::None => swatch,
            BoxEdge::Start => swatch.border_l(px(EDGE_OF_A_BOX)),
            BoxEdge::Sides => swatch
                .border_l(px(EDGE_OF_A_BOX))
                .border_r(px(EDGE_OF_A_BOX)),
            BoxEdge::Box => swatch.border_1(),
        });
    let title = div()
        .flex_1()
        .min_w_0()
        .truncate()
        .when_some(look.font.clone(), Styled::font_family)
        .when(look.bold, |text| text.font_weight(FontWeight::BOLD))
        .when(look.italic, Styled::italic)
        .child(name);
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .items_center()
        .gap(space(8.0))
        .child(swatch)
        .child(title)
        .into_any_element()
}

impl Focusable for StylesDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.list.clone()
    }
}

impl Render for StylesDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let room = room_in(window);
        let width = (in_units(room.width) - AROUND).min(WIDTH);
        let height = (in_units(room.height) - AROUND).min(HEIGHT);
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
