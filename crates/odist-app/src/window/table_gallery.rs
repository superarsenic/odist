use super::button::button;
use super::fields::DISABLED_OPACITY;
use super::styles_dialog::LONGEST_NAME;
use super::table_sample::{TableSample, samples_of};
use super::toolbar::{icon, title_of};
use crate::editor::{EditorView, Page, TableValue, palette};
use crate::files::Project;
use crate::theme::px;
use crate::theme::{Theme, field_height, font_size};
use gpui::{
    AnyElement, App, AppContext, Context, Div, Entity, FocusHandle, Focusable, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, ParentElement, Render, Role, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Subscription, Window, canvas, div, prelude::FluentBuilder,
};
use gpui_base::A11yDisabledExt;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::tooltip::Tooltip;
use odist_core::Id;
use odist_core::style::{Styles, TableStyle, TableStyles, built_in_table_styles};
use std::rc::Rc;

const NEUTRAL: usize = 3;
const PER_ROW: usize = 6;
const PREVIEW_WIDTH: f32 = 47.0;
const PREVIEW_HEIGHT: f32 = 38.0;
const GAP: f32 = 4.0;
const NEW_NAME: &str = "My table style";
const BEFORE_THE_NAME: &str = "Table style: ";

struct Preview {
    key: String,
    label: SharedString,
    sample: Rc<TableSample>,
    focus: FocusHandle,
}

struct OwnStyle {
    id: Id,
    shown: String,
    name: Entity<InputState>,
    _change: Subscription,
}

pub struct TableGallery {
    project: Entity<Project>,
    view: Option<Entity<EditorView>>,
    seen: Option<TableStyles>,
    chosen: String,
    previews: Vec<Preview>,
    own: Vec<OwnStyle>,
    save: FocusHandle,
    _change: Subscription,
}

fn label_of(key: &str) -> SharedString {
    let command = built_in_table_styles()
        .iter()
        .find(|style| style.key == key)
        .map(|style| match style.key.as_str() {
            "" => "editor.table.style.simple".to_owned(),
            key => format!("editor.table.style.{key}"),
        });
    let command = command.and_then(|id| odist_commands::Command::find(&id));
    let title = command.map_or("", |command| title_of(command.id));
    title.strip_prefix(BEFORE_THE_NAME).unwrap_or(title).into()
}

fn rows_of(count: usize) -> Vec<Vec<usize>> {
    let ready_made = built_in_table_styles().len();
    let mut rows = vec![(0..NEUTRAL).collect::<Vec<_>>()];
    let colored: Vec<usize> = (NEUTRAL..ready_made).collect();
    rows.extend(colored.chunks(PER_ROW).map(<[usize]>::to_vec));
    rows.extend((ready_made..count).map(|own| vec![own]));
    rows
}

fn reached(from: usize, key: &str, count: usize) -> Option<usize> {
    let rows = rows_of(count);
    let row = rows.iter().position(|row| row.contains(&from))?;
    let column = rows[row].iter().position(|index| *index == from)?;
    let next_row = match key {
        "left" => return from.checked_sub(1),
        "right" => return Some(from + 1).filter(|next| *next < count),
        "home" => return Some(0),
        "end" => return count.checked_sub(1),
        "up" => row.checked_sub(1)?,
        "down" => row + 1,
        _ => return None,
    };
    let row = rows.get(next_row)?;
    row.get(column).or(row.last()).copied()
}

impl TableGallery {
    pub fn new(project: Entity<Project>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let change = cx.observe_in(&project, window, |gallery, _, window, cx| {
            gallery.follow_styles(window, cx);
        });
        let mut gallery = Self {
            project,
            view: None,
            seen: None,
            chosen: String::new(),
            previews: Vec::new(),
            own: Vec::new(),
            save: cx.focus_handle(),
            _change: change,
        };
        gallery.follow_styles(window, cx);
        gallery
    }

    pub fn follow(&mut self, view: Option<Entity<EditorView>>, cx: &mut Context<Self>) {
        self.view = view;
        self.follow_table(cx);
    }

    fn follow_table(&mut self, cx: &mut Context<Self>) {
        let page = self.view.as_ref().map(|view| view.read(cx).page());
        let chosen = page.and_then(Page::table_style).unwrap_or_default();
        let is_known = self.previews.iter().any(|preview| preview.key == chosen);
        self.chosen = if is_known { chosen } else { String::new() };
        cx.notify();
    }

    fn follow_styles(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let styles = self.project.read(cx).styles().tables.clone();
        if self.seen.as_ref() == Some(&styles) {
            return;
        }
        let ready_made = built_in_table_styles()
            .iter()
            .map(|style| style.key.clone());
        let keys: Vec<String> = ready_made
            .chain(styles.own().map(|id| id.to_string()))
            .collect();
        let samples = samples_of(&keys, &styles);
        let mut former = std::mem::take(&mut self.previews);
        for (key, sample) in keys.into_iter().zip(samples) {
            let known = former.iter().position(|preview| preview.key == key);
            let focus = match known {
                Some(at) => former.swap_remove(at).focus,
                None => cx.focus_handle(),
            };
            let own_name = Id::parse(&key).and_then(|id| styles.name(id));
            let label = own_name.map_or_else(|| label_of(&key), |name| name.to_owned().into());
            self.previews.push(Preview {
                key,
                label,
                sample: Rc::new(sample),
                focus,
            });
        }
        self.follow_names(&styles, window, cx);
        self.seen = Some(styles);
        self.follow_table(cx);
    }

    fn follow_names(&mut self, styles: &TableStyles, window: &mut Window, cx: &mut Context<Self>) {
        let mut former = std::mem::take(&mut self.own);
        for id in styles.own() {
            let name = styles.name(id).unwrap_or_default().to_owned();
            let known = former.iter().position(|own| own.id == id);
            let mut own = match known {
                Some(at) => former.swap_remove(at),
                None => Self::own_style(id, window, cx),
            };
            if own.shown != name {
                own.shown.clone_from(&name);
                own.name
                    .update(cx, |field, cx| field.set_value(name, window, cx));
            }
            self.own.push(own);
        }
    }

    fn own_style(id: Id, window: &mut Window, cx: &mut Context<Self>) -> OwnStyle {
        let name = cx.new(|cx| {
            InputState::new(window, cx).validate(|text, _| text.chars().count() <= LONGEST_NAME)
        });
        let change = cx.subscribe_in(
            &name,
            window,
            move |gallery, _, event, window, cx| match event {
                InputEvent::PressEnter { .. } => {
                    gallery.accept_name(id, window, cx);
                    gallery.return_to_text(window, cx);
                }
                InputEvent::Blur => gallery.accept_name(id, window, cx),
                _ => {}
            },
        );
        OwnStyle {
            id,
            shown: String::new(),
            name,
            _change: change,
        }
    }

    pub fn accept_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids: Vec<Id> = self.own.iter().map(|own| own.id).collect();
        for id in ids {
            self.accept_name(id, window, cx);
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = self.previews.iter().find(|one| one.key == self.chosen);
        if let Some(chosen) = chosen {
            window.focus(&chosen.focus, cx);
        }
    }

    fn return_to_text(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = &self.view {
            window.focus(&view.focus_handle(cx), cx);
        }
    }

    fn change_styles(&self, cx: &mut Context<Self>, change: impl FnOnce(&mut Styles)) {
        self.project
            .update(cx, |project, cx| project.change_styles(change, cx));
    }

    fn accept_name(&self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        let Some(own) = self.own.iter().find(|own| own.id == id) else {
            return;
        };
        let typed = own.name.read(cx).value().trim().to_owned();
        if typed == own.shown {
            return;
        }
        if !typed.is_empty() {
            self.change_styles(cx, |styles| {
                styles.tables.rename(id, &typed);
            });
        }
        let name = self.project.read(cx).styles().tables.name(id);
        let name = name.unwrap_or_default().to_owned();
        own.name
            .update(cx, |field, cx| field.set_value(name, window, cx));
    }

    fn apply(&self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = &self.view {
            let style = TableValue::Style(key.to_owned());
            view.update(cx, |view, cx| {
                view.format(window, cx, |page| page.set_in_table(style));
            });
        }
    }

    fn look_of_table(&self, cx: &App) -> Option<TableStyle> {
        self.view.as_ref()?.read(cx).page().look_as_style()
    }

    fn save_look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(style) = self.look_of_table(cx) else {
            return;
        };
        let id = Id::generate();
        self.change_styles(cx, |styles| {
            styles.tables.add(id, NEW_NAME, style);
        });
        self.follow_styles(window, cx);
        if let Some(own) = self.own.iter().find(|own| own.id == id) {
            self.apply(&id.to_string(), window, cx);
            own.name.update(cx, |name, cx| {
                name.focus(window, cx);
                name.select_all(window, cx);
            });
        }
    }

    fn update_style(&self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(style) = self.look_of_table(cx) {
            self.change_styles(cx, |styles| {
                styles.tables.set(id, style);
            });
            self.apply(&id.to_string(), window, cx);
        }
    }

    fn remove(&mut self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        self.change_styles(cx, |styles| {
            styles.tables.remove(id);
        });
        self.follow_styles(window, cx);
        let view = self.view.as_ref().map(|view| view.focus_handle(cx));
        if !view.is_some_and(|view| view.is_focused(window)) {
            self.focus(window, cx);
        }
    }

    fn step(&self, from: usize, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        if event.keystroke.modifiers.modified() {
            return;
        }
        if let Some(next) = reached(from, key, self.previews.len()) {
            cx.stop_propagation();
            window.focus(&self.previews[next].focus, cx);
        }
    }

    fn preview(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::of(cx);
        let preview = &self.previews[index];
        let is_chosen = preview.key == self.chosen;
        let has_pages = !self.project.read(cx).page_setup().pageless;
        let colors = palette(&theme, has_pages);
        let sample = Rc::clone(&preview.sample);
        let (key, label) = (preview.key.clone(), preview.label.clone());
        let selector = format!("table-style-{label}");
        let edge = if is_chosen {
            theme.accent
        } else {
            theme.border
        };
        div()
            .id(SharedString::from(format!("table-style-{key}")))
            .debug_selector(move || selector)
            .role(Role::RadioButton)
            .aria_label(label.clone())
            .aria_selected(is_chosen)
            .track_focus(&preview.focus.clone().tab_stop(is_chosen))
            .min_w_0()
            .w(px(PREVIEW_WIDTH))
            .h(px(PREVIEW_HEIGHT))
            .map(|preview| {
                if is_chosen {
                    preview.border_2().p(px(1.0))
                } else {
                    preview.border_1().p(px(2.0))
                }
            })
            .rounded(theme.radius)
            .border_color(edge)
            .hover(|style| style.bg(theme.hover))
            .focus(|style| style.border_color(theme.text))
            .tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_key_down(cx.listener(move |gallery, event, window, cx| {
                gallery.step(index, event, window, cx);
            }))
            .on_click(cx.listener(move |gallery, _, window, cx| gallery.apply(&key, window, cx)))
            .child(
                canvas(
                    |_, _, _| {},
                    move |area, (), window, _| sample.paint(area, &colors, window),
                )
                .size_full(),
            )
            .into_any_element()
    }

    fn own_row(&self, own: &OwnStyle, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let id = own.id;
        let selector = format!("table-style-name-{}", own.shown);
        let name = Input::new(&own.name)
            .aria_label("Name of the table style")
            .h(field_height())
            .text_size(font_size());
        let update = tool("match", "Update to match this table", &own.shown, cx).on_click(
            cx.listener(move |gallery, _, window, cx| {
                gallery.update_style(id, window, cx);
            }),
        );
        let remove = tool("trash", "Delete this style", &own.shown, cx)
            .on_click(cx.listener(move |gallery, _, window, cx| gallery.remove(id, window, cx)));
        div()
            .flex()
            .items_center()
            .gap(px(GAP))
            .child(self.preview(index, cx))
            .child(
                div()
                    .debug_selector(move || selector)
                    .flex_1()
                    .min_w(px(0.0))
                    .child(name),
            )
            .child(update)
            .child(remove)
            .into_any_element()
    }

    fn save_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let is_enabled = self.project.read(cx).can_change_look();
        button(
            "save-table-style",
            "Save this look as a style",
            &self.save,
            cx,
        )
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .map(|save| {
            if is_enabled {
                save.on_click(cx.listener(|gallery, _, window, cx| {
                    gallery.save_look(window, cx);
                }))
            } else {
                save.opacity(DISABLED_OPACITY)
            }
        })
        .a11y_disabled(!is_enabled)
        .into_any_element()
    }
}

fn tool(name: &'static str, title: &'static str, style: &str, cx: &App) -> Stateful<Div> {
    let theme = Theme::of(cx);
    let selector = format!("{title}: {style}");
    div()
        .id(SharedString::from(selector.clone()))
        .role(Role::Button)
        .aria_label(selector.clone())
        .debug_selector(move || selector)
        .tab_index(0)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(field_height())
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border.opacity(0.0))
        .hover(|style| style.bg(theme.hover))
        .focus(|style| style.border_color(theme.accent))
        .child(icon(name, 16.0, theme.text))
        .tooltip(move |window, cx| Tooltip::new(title).build(window, cx))
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
}

impl Render for TableGallery {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ready_made = built_in_table_styles().len();
        let mut rows = Vec::new();
        for row in rows_of(ready_made) {
            let mut previews = Vec::new();
            for index in row {
                previews.push(self.preview(index, cx));
            }
            let row = div().flex().gap(px(GAP)).children(previews);
            rows.push(row.into_any_element());
        }
        for (place, own) in self.own.iter().enumerate() {
            rows.push(self.own_row(own, ready_made + place, cx));
        }
        rows.push(self.save_button(cx));
        div()
            .id("table-styles")
            .role(Role::RadioGroup)
            .aria_label("Table styles")
            .flex()
            .flex_col()
            .gap(px(GAP))
            .children(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_ready_made_style_has_a_name() {
        let labels = built_in_table_styles().iter();
        let labels: Vec<_> = labels.map(|style| label_of(&style.key)).collect();
        assert_eq!(labels.len(), 27);
        assert_eq!(labels[0], "Simple grid");
        assert!(labels.iter().all(|label| !label.is_empty()));
    }

    #[test]
    fn the_arrows_reach_every_style_and_stop_at_the_ends() {
        let count = 29;
        assert_eq!(reached(0, "down", count), Some(3));
        assert_eq!(reached(8, "up", count), Some(2));
        assert_eq!(reached(4, "down", count), Some(10));
        assert_eq!(reached(26, "down", count), Some(27));
        assert_eq!(reached(27, "down", count), Some(28));
        assert_eq!(reached(27, "up", count), Some(21));
        assert_eq!(reached(28, "down", count), None);
        assert_eq!(reached(28, "right", count), None);
        assert_eq!(reached(0, "left", count), None);
        assert_eq!(reached(0, "up", count), None);
        assert_eq!(reached(5, "a", count), None);
    }
}
