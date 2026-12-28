use super::block_field_row::{BlockFieldRow, RowEvent};
use super::box_choices::name_of_box;
use super::button::button;
use super::dialogs::{Dismiss, field, heading, styled_frame};
use super::fields::{Choices, DISABLED_OPACITY, choice_field, named_choices, section};
use crate::editor::StylePreview;
use crate::files::Project;
use crate::platform::room_in;
use crate::theme::px;
use crate::theme::{Theme, small_font_size};
use crate::theme::{in_units, row_height, space};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render, Role, ScrollHandle,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder,
};
use gpui_base::A11yDisabledExt;
use gpui_component::FocusTrapElement;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::scroll::ScrollableElement;
use gpui_component::select::{SelectEvent, SelectState};
use odist_core::StyleRef;
use odist_core::style::{
    BlockField, BlockStyles, BlockType, BoxStyleRef, FieldContent, LONGEST_BLOCK_NAME, MOST_FIELDS,
    short_line,
};
use std::sync::Arc;

const WIDTH: f32 = 920.0;
const HEIGHT: f32 = 740.0;
const AROUND: f32 = 32.0;
const LIST_WIDTH: f32 = 236.0;
const BOX_WIDTH: f32 = 150.0;
const ROW: f32 = 34.0;
const PREVIEW_SHARE: f32 = 0.42;
const NAME_OF_NEW_BLOCKS: &str = "New block";

pub struct BlockStylesClosed;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    New,
    Delete,
    AddField,
    Undo,
    Done,
}

impl Act {
    const COUNT: usize = 5;
}

struct Row {
    row: Entity<BlockFieldRow>,
    _events: Subscription,
}

struct Form {
    shown: BlockType,
    is_own: bool,
    name: Entity<InputState>,
    box_styles: Vec<BoxStyleRef>,
    box_style: Entity<SelectState<Choices>>,
    rows: Vec<Row>,
    _changes: [Subscription; 2],
}

pub struct BlockStylesDialog {
    project: Entity<Project>,
    before: BlockStyles,
    form: Option<Form>,
    preview: Entity<StylePreview>,
    container: FocusHandle,
    list: FocusHandle,
    list_scroll: ScrollHandle,
    form_scroll: ScrollHandle,
    buttons: [FocusHandle; Act::COUNT],
}

impl EventEmitter<BlockStylesClosed> for BlockStylesDialog {}

fn blank_field(name: Arc<str>) -> BlockField {
    BlockField {
        name,
        title: Arc::default(),
        content: FieldContent::Text(StyleRef::default()),
    }
}

fn blank_block() -> BlockType {
    let mut block = BlockType {
        id: Arc::default(),
        name: NAME_OF_NEW_BLOCKS.into(),
        box_style: Some(BoxStyleRef::Sidebar),
        fields: Vec::new(),
    };
    block.fields.push(blank_field(block.free_field_name()));
    block
}

impl BlockStylesDialog {
    pub fn new(
        project: Entity<Project>,
        current: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let fonts = project.read(cx).fonts().clone();
        let mut dialog = Self {
            before: project.read(cx).styles().blocks.clone(),
            project,
            form: None,
            preview: cx.new(|_| StylePreview::new(fonts)),
            container: cx.focus_handle(),
            list: cx.focus_handle().tab_stop(true),
            list_scroll: ScrollHandle::new(),
            form_scroll: ScrollHandle::new(),
            buttons: [(); Act::COUNT].map(|()| cx.focus_handle()),
        };
        let blocks = dialog.blocks(cx);
        let known = blocks.iter().find(|block| Some(&*block.id) == current);
        let first = known.or(blocks.first()).cloned();
        dialog.show(first, window, cx);
        dialog
    }

    fn blocks(&self, cx: &App) -> Vec<BlockType> {
        self.project.read(cx).block_types()
    }

    fn show(&mut self, block: Option<BlockType>, window: &mut Window, cx: &mut Context<Self>) {
        self.form = block.map(|block| self.form_of(block, window, cx));
        self.show_preview(cx);
        cx.notify();
    }

    fn form_of(&self, shown: BlockType, window: &mut Window, cx: &mut Context<Self>) -> Form {
        let project = self.project.read(cx);
        let is_own = project.styles().blocks.get(&shown.id).is_some();
        let is_enabled = is_own && project.can_change_look();
        let box_styles: Vec<BoxStyleRef> = project.styles().boxes.keys().collect();
        let names = box_styles.iter().map(|style| name_of_box(project, *style));
        let names: Vec<String> = names.collect();
        let chosen = shown.box_style.unwrap_or_default();
        let chosen = box_styles.iter().position(|style| *style == chosen);
        let name = shown.name.to_string();
        let name = cx.new(|cx| {
            InputState::new(window, cx)
                .validate(|text, _| text.chars().count() <= LONGEST_BLOCK_NAME)
                .default_value(name)
        });
        let box_style = named_choices(names, chosen.unwrap_or(0), window, cx);
        let changes = [
            cx.subscribe_in(&name, window, |dialog, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    dialog.accept_typed(window, cx);
                }
            }),
            cx.subscribe_in(&box_style, window, |dialog, _, event, window, cx| {
                if let SelectEvent::Confirm(Some(index)) = event {
                    dialog.choose_box(*index, window, cx);
                }
            }),
        ];
        let count = shown.fields.len();
        let mut rows = Vec::new();
        for (index, content) in shown.fields.iter().cloned().enumerate() {
            let project = self.project.clone();
            let row = cx.new(|cx| {
                BlockFieldRow::new(&project, content, (index, count), is_enabled, window, cx)
            });
            let events = cx.subscribe_in(&row, window, move |dialog, _, event, window, cx| {
                dialog.change_row(index, *event, window, cx);
            });
            rows.push(Row {
                row,
                _events: events,
            });
        }
        Form {
            shown,
            is_own,
            name,
            box_styles,
            box_style,
            rows,
            _changes: changes,
        }
    }

    fn typed(&self, cx: &App) -> Option<BlockType> {
        let form = self.form.as_ref().filter(|form| form.is_own)?;
        let name = form.name.read(cx).value();
        let rows = form.rows.iter();
        Some(BlockType {
            name: short_line(&name).map_or_else(|| form.shown.name.clone(), Arc::from),
            fields: rows.map(|row| row.row.read(cx).content(cx)).collect(),
            ..form.shown.clone()
        })
    }

    fn accept_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(block) = self.typed(cx) {
            self.keep(block, window, cx);
        }
    }

    fn keep(&mut self, block: BlockType, window: &mut Window, cx: &mut Context<Self>) {
        let is_same = |form: &Form| form.shown == block && form.is_own;
        let is_enabled = self.project.read(cx).can_change_look();
        if self.form.as_ref().is_some_and(is_same) || !is_enabled {
            return;
        }
        let id = block.id.clone();
        self.change(cx, |blocks| blocks.put(block));
        let kept = self.project.read(cx).styles().blocks.get(&id).cloned();
        if let Some((form, kept)) = self.form.as_mut().zip(kept) {
            if *form.name.read(cx).value() != *kept.name {
                let name = kept.name.to_string();
                form.name
                    .update(cx, |field, cx| field.set_value(name, window, cx));
            }
            form.shown = kept;
        }
        self.show_preview(cx);
        cx.notify();
    }

    fn change(&self, cx: &mut Context<Self>, change: impl FnOnce(&mut BlockStyles)) {
        self.project.update(cx, |project, cx| {
            project.change_styles(|styles| change(&mut styles.blocks), cx);
        });
    }

    fn choose_box(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let form = self.form.as_ref();
        let style = form.and_then(|form| form.box_styles.get(index).copied());
        if let Some(block) = self.typed(cx) {
            let block = BlockType {
                box_style: style,
                ..block
            };
            self.keep(block, window, cx);
        }
    }

    fn change_row(
        &mut self,
        index: usize,
        event: RowEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.accept_typed(window, cx);
        let Some(mut block) = self.typed(cx).filter(|block| index < block.fields.len()) else {
            return;
        };
        let last = block.fields.len() - 1;
        let shown = match event {
            RowEvent::Changed => return,
            RowEvent::KindChanged => index,
            RowEvent::MovedUp if index > 0 => {
                block.fields.swap(index, index - 1);
                index - 1
            }
            RowEvent::MovedDown if index < last => {
                block.fields.swap(index, index + 1);
                index + 1
            }
            RowEvent::Removed if last > 0 => {
                block.fields.remove(index);
                index.min(last - 1)
            }
            RowEvent::MovedUp | RowEvent::MovedDown | RowEvent::Removed => return,
        };
        self.keep(block.clone(), window, cx);
        self.show(Some(block), window, cx);
        self.focus_row(shown, event == RowEvent::KindChanged, window, cx);
    }

    fn focus_row(
        &self,
        index: usize,
        at_its_kind: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rows = self.form.as_ref().map(|form| &form.rows);
        let Some(row) = rows.and_then(|rows| rows.get(index)) else {
            return;
        };
        self.form_scroll.scroll_to_item(index);
        row.row.clone().update(cx, |row, cx| {
            if at_its_kind {
                row.focus_kind(window, cx);
            } else {
                row.focus_title(window, cx);
            }
        });
    }

    fn show_preview(&self, cx: &mut Context<Self>) {
        let project = self.project.read(cx);
        let has_pages = !project.page_setup().pageless;
        let styles = project.styles().clone();
        let block = self.form.as_ref().map(|form| form.shown.clone());
        self.preview.update(cx, |preview, cx| {
            preview.show_block(block.as_ref(), styles, has_pages, cx);
        });
    }

    fn select(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.accept_typed(window, cx);
        let blocks = self.blocks(cx);
        let index = blocks.iter().position(|block| *block.id == *id);
        if let Some(index) = index {
            self.list_scroll.scroll_to_item(index);
            self.form_scroll.set_offset(gpui::Point::default());
            self.show(blocks.get(index).cloned(), window, cx);
        }
    }

    fn step(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let blocks = self.blocks(cx);
        let Some(form) = &self.form else {
            return;
        };
        let current = blocks.iter().position(|block| block.id == form.shown.id);
        let current = current.unwrap_or(0);
        let next = match event.keystroke.key.as_str() {
            "down" => current + 1,
            "up" => current.saturating_sub(1),
            "home" => 0,
            "end" => blocks.len().saturating_sub(1),
            _ => return,
        };
        cx.stop_propagation();
        if let Some(next) = blocks.get(next).filter(|_| next != current) {
            self.select(&next.id, window, cx);
        }
    }

    fn can(&self, act: Act, cx: &App) -> bool {
        let project = self.project.read(cx);
        let own = self.form.as_ref().filter(|form| form.is_own);
        let is_possible = match act {
            Act::Done => return true,
            Act::New => true,
            Act::Delete => own.is_some(),
            Act::AddField => own.is_some_and(|form| form.rows.len() < MOST_FIELDS),
            Act::Undo => self.before != project.styles().blocks,
        };
        is_possible && project.can_change_look()
    }

    fn act(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        self.accept_typed(window, cx);
        if !self.can(act, cx) {
            return;
        }
        let current = self.form.as_ref().map(|form| form.shown.clone());
        match act {
            Act::New => {
                let block = current.unwrap_or_else(blank_block);
                let block = BlockType {
                    name: NAME_OF_NEW_BLOCKS.into(),
                    ..block.as_own()
                };
                let id = block.id.clone();
                self.change(cx, |blocks| blocks.put(block));
                self.select(&id, window, cx);
                if let Some(form) = &self.form {
                    form.name.update(cx, |name, cx| {
                        name.focus(window, cx);
                        name.select_all(window, cx);
                    });
                }
            }
            Act::Delete => {
                if let Some(current) = current {
                    self.change(cx, |blocks| blocks.remove(&current.id));
                }
                let first = self.blocks(cx).first().cloned();
                self.show(first, window, cx);
                window.focus(&self.list, cx);
            }
            Act::AddField => {
                if let Some(mut block) = current {
                    block.fields.push(blank_field(block.free_field_name()));
                    let last = block.fields.len() - 1;
                    self.keep(block.clone(), window, cx);
                    self.show(Some(block), window, cx);
                    self.focus_row(last, false, window, cx);
                }
            }
            Act::Undo => {
                let before = self.before.clone();
                self.change(cx, |blocks| *blocks = before);
                let blocks = self.blocks(cx);
                let same = |block: &&BlockType| {
                    current
                        .as_ref()
                        .is_some_and(|current| current.id == block.id)
                };
                let shown = blocks.iter().find(same).or(blocks.first()).cloned();
                self.show(shown, window, cx);
                window.focus(&self.list, cx);
            }
            Act::Done => cx.emit(BlockStylesClosed),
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
        block: &BlockType,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = Theme::of(cx);
        let form = self.form.as_ref();
        let is_current = form.is_some_and(|form| form.shown.id == block.id);
        let is_own = self.project.read(cx).styles().blocks.get(&block.id);
        let is_example = is_own.is_none();
        let name = SharedString::from(block.name.to_string());
        let (selector, id) = (format!("block-style-{name}"), block.id.clone());
        div()
            .id(("block-style", index))
            .debug_selector(move || selector)
            .role(Role::ListBoxOption)
            .aria_label(name.clone())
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
            .gap(space(6.0))
            .rounded(theme.radius)
            .border_1()
            .border_color(if is_current && self.list.is_focused(window) {
                theme.accent
            } else {
                theme.border.opacity(0.0)
            })
            .map(|row| match is_current {
                true => row.bg(theme.accent_soft),
                false => row.hover(|style| style.bg(theme.hover)),
            })
            .child(div().flex_1().min_w_0().truncate().child(name))
            .when(is_example, |row| {
                let badge = div().text_size(small_font_size()).text_color(theme.muted);
                row.child(badge.child("Example"))
            })
            .on_click(cx.listener(move |dialog, _, window, cx| dialog.select(&id, window, cx)))
            .into_any_element()
    }

    fn left_side(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let mut rows = Vec::new();
        for (index, block) in self.blocks(cx).iter().enumerate() {
            rows.push(self.list_row(index, block, window, cx));
        }
        let list = div()
            .id("block-styles")
            .role(Role::ListBox)
            .aria_label("Block styles")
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
            .p(space(14.0))
            .flex()
            .flex_col()
            .gap(space(8.0))
            .border_r_1()
            .border_color(Theme::of(cx).border)
            .child(heading("Block styles"))
            .child(list)
            .child(buttons)
            .into_any_element()
    }

    fn title_row(&self, form: &Form, window: &Window, cx: &App) -> AnyElement {
        let is_enabled = form.is_own && self.project.read(cx).can_change_look();
        let name = Input::new(&form.name)
            .aria_label("Name of the block")
            .disabled(!is_enabled);
        let name = div()
            .debug_selector(|| "block-name".into())
            .flex_1()
            .min_w_0()
            .child(field(&form.name, name, window, cx));
        let style = choice_field(&form.box_style, "block-", "Box style", is_enabled, cx);
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(space(10.0))
            .child(name)
            .child(div().text_color(Theme::of(cx).muted).child("Box style"))
            .child(div().w(px(BOX_WIDTH)).child(style))
            .into_any_element()
    }

    fn right_side(&self, height: f32, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::of(cx);
        let preview = div()
            .flex_none()
            .h(px(height * PREVIEW_SHARE))
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .overflow_hidden()
            .child(self.preview.clone());
        let form = self.form.as_ref();
        let title = form.map(|form| self.title_row(form, window, cx));
        let rows = form.into_iter().flat_map(|form| &form.rows);
        let rows = div()
            .id("block-fields")
            .size_full()
            .track_scroll(&self.form_scroll)
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(space(6.0))
            .children(rows.map(|row| row.row.clone()));
        let rows = div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(rows)
            .vertical_scrollbar(&self.form_scroll);
        let bottom = div()
            .flex_none()
            .flex()
            .gap(space(6.0))
            .child(self.button(Act::AddField, "Add a field", cx))
            .child(self.button(Act::Undo, "Undo changes", cx))
            .child(div().flex_1())
            .child(self.button(Act::Done, "Done", cx));
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .p(space(14.0))
            .flex()
            .flex_col()
            .gap(space(10.0))
            .children(title)
            .child(preview)
            .child(section("FIELDS", cx))
            .child(rows)
            .child(bottom)
            .into_any_element()
    }
}

impl Focusable for BlockStylesDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.list.clone()
    }
}

impl Render for BlockStylesDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let room = room_in(window);
        let width = (in_units(room.width) - AROUND).min(WIDTH);
        let height = (in_units(room.height) - AROUND).min(HEIGHT);
        styled_frame(width, cx)
            .role(Role::Dialog)
            .aria_label("Block styles")
            .debug_selector(|| "block-styles-dialog".into())
            .h(px(height))
            .flex()
            .on_action(cx.listener(|dialog, _: &Dismiss, window, cx| {
                dialog.act(Act::Done, window, cx);
            }))
            .child(self.left_side(window, cx))
            .child(self.right_side(height, window, cx))
            .focus_trap("block-styles-dialog", &self.container)
    }
}
