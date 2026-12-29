use super::button::button;
use super::commands::WindowCommand;
use super::dialogs::{error_text, field};
use super::shortcut_field::ShortcutField;
use crate::files::Project;
use crate::keys::{KeyFile, Keys};
use crate::theme::{Theme, small_font_size};
use crate::theme::{px, row_height, space};
use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, InteractiveElement, IntoElement,
    KeyBinding, ParentElement, Render, Role, ScrollStrategy, SharedString,
    StatefulInteractiveElement, Styled, Subscription, UniformListScrollHandle, Window, actions,
    div, prelude::FluentBuilder, uniform_list,
};
use gpui_base::A11yDisabledExt;
use gpui_component::input::{Input, InputEvent, InputState};
use odist_commands::{COMMANDS, KeymapFile, Leader, Problem, default_shortcuts, spelled};

actions!(key_list, [Next, Previous]);

const CONTEXT: &str = "OdistKeyList";
const ROW: f32 = 30.0;
const SEQUENCE_WIDTH: f32 = 90.0;
const KEYS_WIDTH: f32 = 170.0;
const LEADER_WIDTH: f32 = 90.0;
const LONGEST_SEQUENCE: usize = 8;
const TOOLTIP: &str = "Click, then press the keys that run this command";

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("down", Next, Some(CONTEXT)),
        KeyBinding::new("up", Previous, Some(CONTEXT)),
    ]);
}

pub struct FileAsked(pub WindowCommand);

struct Row {
    id: String,
    title: SharedString,
    category: &'static str,
    keys: SharedString,
    sequences: SharedString,
    is_changed: bool,
}

pub struct KeyList {
    project: Entity<Project>,
    uses_vim: bool,
    query: Entity<InputState>,
    sequence: Entity<InputState>,
    rows: Vec<Row>,
    shown: Vec<usize>,
    selected: usize,
    problem: Option<String>,
    shortcut: Entity<ShortcutField>,
    scroll: UniformListScrollHandle,
    reset: FocusHandle,
    files: [FocusHandle; 2],
    _changes: [Subscription; 3],
}

impl EventEmitter<FileAsked> for KeyList {}

impl KeyList {
    pub fn new(
        project: Entity<Project>,
        uses_vim: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let query = cx.new(|cx| InputState::new(window, cx).placeholder("Search commands or keys"));
        let sequence = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("None")
                .validate(|text, _| text.chars().count() <= LONGEST_SEQUENCE)
        });
        let shortcut = cx.new(|cx| ShortcutField::new(project.clone(), TOOLTIP, window, cx));
        let changes = [
            cx.subscribe_in(&query, window, |list, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change) {
                    list.search(window, cx);
                }
            }),
            cx.subscribe_in(&sequence, window, |list, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    list.keep_sequence(cx);
                }
            }),
            cx.observe_global_in::<Keys>(window, |list, window, cx| {
                let keys_of = |list: &Self| {
                    let row = list.chosen()?;
                    Some((row.id.clone(), row.keys.clone(), row.sequences.clone()))
                };
                let before = keys_of(list);
                list.read_again(cx);
                if keys_of(list) == before {
                    cx.notify();
                } else {
                    list.show_selected(window, cx);
                }
            }),
        ];
        let mut list = Self {
            project,
            uses_vim,
            query,
            sequence,
            rows: Vec::new(),
            shown: Vec::new(),
            selected: 0,
            problem: None,
            shortcut,
            scroll: UniformListScrollHandle::new(),
            reset: cx.focus_handle(),
            files: [(); 2].map(|()| cx.focus_handle()),
            _changes: changes,
        };
        list.read_again(cx);
        list.show_selected(window, cx);
        list
    }

    fn read_again(&mut self, cx: &mut Context<Self>) {
        let chosen = self.chosen().map(|row| row.id.clone());
        let keys = cx.global::<Keys>();
        let commands = COMMANDS
            .iter()
            .map(|command| (command.id, command.title, command.category.title()));
        let own = keys
            .own_commands()
            .iter()
            .map(|own| (own.id.as_str(), own.title.as_str(), own.category.title()));
        let standard = Leader::standard();
        self.rows = commands
            .chain(own)
            .map(|(id, title, category)| {
                let shortcuts = keys.keymap.shortcuts(id);
                let written: Vec<String> = shortcuts.iter().map(ToString::to_string).collect();
                let sequences = keys.keymap.leader.sequences_of(id);
                let is_changed =
                    shortcuts != default_shortcuts(id) || sequences != standard.sequences_of(id);
                let spoken: Vec<String> = sequences.iter().map(|keys| spelled(keys)).collect();
                Row {
                    id: id.to_owned(),
                    title: title.to_owned().into(),
                    category,
                    keys: written.join(", ").into(),
                    sequences: spoken.join(", ").into(),
                    is_changed,
                }
            })
            .collect();
        self.filter(chosen.as_deref(), cx);
    }

    fn filter(&mut self, chosen: Option<&str>, cx: &mut Context<Self>) {
        let query = self.query.read(cx).value();
        let query = query.trim().to_lowercase();
        let words: Vec<&str> = query.split_whitespace().collect();
        let found = self.rows.iter().enumerate().filter(|(_, row)| {
            let title = row.title.to_lowercase();
            words.iter().all(|word| title.contains(word))
                || row.keys.to_lowercase().contains(&query)
        });
        self.shown = found.map(|(index, _)| index).collect();
        let place = chosen.and_then(|id| {
            let mut shown = self.shown.iter();
            shown.position(|index| self.rows[*index].id == id)
        });
        self.selected = place.unwrap_or(0);
        cx.notify();
    }

    fn search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.filter(None, cx);
        self.show_selected(window, cx);
    }

    fn chosen(&self) -> Option<&Row> {
        self.rows.get(*self.shown.get(self.selected)?)
    }

    fn select(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = index.min(self.shown.len().saturating_sub(1));
        self.show_selected(window, cx);
    }

    fn show_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.problem = None;
        self.scroll
            .scroll_to_item(self.selected, ScrollStrategy::Nearest);
        let id = self.chosen().map(|row| row.id.clone()).unwrap_or_default();
        let leader = &cx.global::<Keys>().keymap.leader;
        let sequence = leader.sequences_of(&id).first().map(ToString::to_string);
        let sequence = sequence.unwrap_or_default();
        self.shortcut.update(cx, |field, cx| field.follow(id, cx));
        self.sequence.update(cx, |input, cx| {
            if input.value() != sequence {
                input.set_value(sequence, window, cx);
            }
        });
        cx.notify();
    }

    fn keep_sequence(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.chosen().map(|row| row.id.clone()) else {
            return;
        };
        let wanted = self.sequence.read(cx).value().to_string();
        let keys = cx.global::<Keys>();
        let present = keys.keymap.leader.sequences_of(&id);
        if present.first().copied().unwrap_or_default() == wanted {
            self.problem = None;
            cx.notify();
            return;
        }
        if let Err(user) = keys.keymap.leader.may_bind(&wanted, &id) {
            let title = keys.title_of(&user).unwrap_or(&user).to_owned();
            self.problem = Some(format!("These keys clash with “{title}”"));
            cx.notify();
            return;
        }
        self.write(cx, move |file| file.set_leader_keys(&id, &wanted));
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.chosen().map(|row| row.id.clone()) {
            self.write(cx, move |file| {
                file.reset_shortcuts(&id)?;
                file.reset_leader_keys_of(&id)
            });
        }
    }

    fn write(
        &mut self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut KeymapFile) -> Result<(), Problem> + Send + 'static,
    ) {
        let file = KeyFile::in_folder(&self.project.read(cx).data_folder());
        let writing = cx.background_spawn(async move { file.change(change) });
        cx.spawn(async move |list, cx| {
            let problem = match writing.await {
                Ok(file) => {
                    cx.update(|cx| {
                        cx.global_mut::<Keys>().use_file(file);
                        cx.refresh_windows();
                    });
                    None
                }
                Err(problem) => Some(problem),
            };
            let _ = list.update(cx, |list, cx| {
                list.problem = problem;
                cx.notify();
            });
        })
        .detach();
    }

    fn row(&self, place: usize, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let theme = Theme::of(cx);
        let row = self.rows.get(*self.shown.get(place)?)?;
        let is_selected = place == self.selected;
        let keys = format!("{}  {}", row.keys, row.sequences);
        let selector = format!("key-row-{}", row.id);
        let quiet = theme.detail(is_selected);
        let ink = if row.is_changed { theme.accent } else { quiet };
        let cell = |width: f32, text: SharedString| {
            div()
                .flex_none()
                .w(px(width))
                .truncate()
                .text_size(small_font_size())
                .text_color(ink)
                .child(text)
        };
        let shown = div()
            .id(("key-row", place))
            .debug_selector(move || selector)
            .role(Role::ListBoxOption)
            .aria_label(row.title.clone())
            .aria_description(keys.trim().to_owned())
            .aria_selected(is_selected)
            .aria_position_in_set(place + 1)
            .aria_size_of_set(self.shown.len())
            .when(
                is_selected,
                StatefulInteractiveElement::aria_active_descendant,
            )
            .h(px(row_height(ROW)))
            .w_full()
            .px(px(8.0))
            .flex()
            .items_center()
            .gap(space(10.0))
            .rounded(theme.radius)
            .map(|shown| {
                if is_selected {
                    shown.bg(theme.accent_soft)
                } else {
                    shown.hover(|style| style.bg(theme.hover))
                }
            })
            .child(div().flex_1().min_w_0().truncate().child(row.title.clone()))
            .child(
                div()
                    .flex_none()
                    .text_size(small_font_size())
                    .text_color(quiet)
                    .child(row.category),
            )
            .child(cell(KEYS_WIDTH, row.keys.clone()))
            .when(self.uses_vim, |shown| {
                shown.child(cell(LEADER_WIDTH, row.sequences.clone()))
            })
            .on_click(cx.listener(move |list, _, window, cx| list.select(place, window, cx)));
        Some(shown)
    }

    fn list(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let rows = cx.processor(|list: &mut Self, range: std::ops::Range<usize>, _, cx| {
            let mut rows = Vec::new();
            for place in range {
                rows.extend(list.row(place, cx));
            }
            rows
        });
        div()
            .id("key-rows")
            .role(Role::ListBox)
            .aria_label("Commands")
            .flex_1()
            .min_h_0()
            .child(
                uniform_list("key-row-list", self.shown.len(), rows)
                    .track_scroll(&self.scroll)
                    .size_full(),
            )
    }

    fn details(&self, window: &Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let row = self.chosen()?;
        let theme = Theme::of(cx);
        let title = row.title.clone();
        let sequence = self.uses_vim.then(|| {
            let input = Input::new(&self.sequence).aria_label("Keys after the leader");
            div()
                .flex()
                .items_center()
                .gap(space(8.0))
                .child("After the leader")
                .child(
                    div().flex().w(px(SEQUENCE_WIDTH)).child(
                        field(&self.sequence, input, window, cx)
                            .debug_selector(|| "key-sequence".into()),
                    ),
                )
        });
        let reset = row.is_changed.then(|| {
            button("key-reset", "Reset", &self.reset, cx)
                .debug_selector(|| "key-reset".into())
                .on_click(cx.listener(|list, _, _, cx| list.reset(cx)))
                .a11y_disabled(false)
        });
        Some(
            div()
                .flex_none()
                .pt(space(8.0))
                .border_t_1()
                .border_color(theme.border)
                .flex()
                .flex_col()
                .gap(space(8.0))
                .child(div().truncate().child(title))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(space(14.0))
                        .child(self.shortcut.clone())
                        .children(sequence)
                        .children(reset),
                )
                .children(
                    self.problem
                        .clone()
                        .map(|problem| error_text(problem.into())),
                ),
        )
    }
}

impl Render for KeyList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let input = Input::new(&self.query).aria_label("Search commands or keys");
        let files = [
            ("Key bindings file", WindowCommand::EditKeys),
            ("Vim mappings file", WindowCommand::EditMappings),
        ];
        let offered = if self.uses_vim { 2 } else { 1 };
        let mut buttons = Vec::new();
        for ((label, command), focus) in files.into_iter().zip(&self.files).take(offered) {
            let opener = button(label, label, focus, cx)
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(FileAsked(command))))
                .a11y_disabled(false);
            buttons.push(opener);
        }
        let nothing = self
            .shown
            .is_empty()
            .then(|| div().p(space(8.0)).child("No command found"));
        div()
            .size_full()
            .key_context(CONTEXT)
            .on_action(cx.listener(|list, _: &Next, window, cx| {
                list.select(list.selected + 1, window, cx);
            }))
            .on_action(cx.listener(|list, _: &Previous, window, cx| {
                list.select(list.selected.saturating_sub(1), window, cx);
            }))
            .flex()
            .flex_col()
            .gap(space(8.0))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .gap(space(8.0))
                    .child(
                        div().flex().flex_1().child(
                            field(&self.query, input, window, cx)
                                .debug_selector(|| "key-search".into()),
                        ),
                    )
                    .children(buttons),
            )
            .children(nothing)
            .child(self.list(cx))
            .children(self.details(window, cx))
    }
}
