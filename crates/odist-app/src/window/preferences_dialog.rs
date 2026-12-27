use super::button::{button, tick_mark};
use super::dialogs::{Dismiss, field, heading, styled_frame};
use super::fields::{Choices, DISABLED_OPACITY, choice_field, named_choices, section, show_choice};
use super::installed_extensions::InstalledList;
use super::quiet::SWITCH_QUIET;
use crate::editor::Writer;
use crate::files::Project;
use crate::keys::Keys;
use crate::theme::{FIELD_HEIGHT, PALETTES, Palette, RADIUS, SMALL_FONT_SIZE, Theme};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render, Role, ScrollHandle,
    StatefulInteractiveElement, Styled, Subscription, Toggled, Window, div, prelude::FluentBuilder,
    px,
};
use gpui_base::A11yDisabledExt;
use gpui_component::FocusTrapElement;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::scroll::ScrollableElement;
use gpui_component::select::{SelectEvent, SelectState};
use gpui_component::tooltip::Tooltip;
use odist_commands::Command;
use odist_workspace::{INCLUDED_EXTENSIONS, LightOrDark, Switch};

const WIDTH: f32 = 960.0;
const HEIGHT: f32 = 740.0;
const AROUND: f32 = 32.0;
const LIST_WIDTH: f32 = 230.0;
const ROW: f32 = 34.0;
const LABEL_WIDTH: f32 = 112.0;
const CHOICE_WIDTH: f32 = 200.0;
const NAME_WIDTH: f32 = 320.0;

const LIGHT_OR_DARK: [(LightOrDark, &str); 3] = [
    (LightOrDark::System, "Like the system"),
    (LightOrDark::Light, "Light"),
    (LightOrDark::Dark, "Dark"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Topic {
    Appearance,
    Editing,
    DistractionFree,
    Extensions,
    Start,
    Author,
}

impl Topic {
    const ALL: [Self; 6] = [
        Self::Appearance,
        Self::Editing,
        Self::DistractionFree,
        Self::Extensions,
        Self::Start,
        Self::Author,
    ];

    const fn title(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::Editing => "Editing",
            Self::DistractionFree => "Distraction-free",
            Self::Extensions => "Extensions",
            Self::Start => "Start",
            Self::Author => "Author",
        }
    }

    const fn groups(self) -> &'static [Group] {
        match self {
            Self::Appearance => &[
                ("COLOURS", &[Switch::WhitePages]),
                (
                    "WINDOW",
                    &[Switch::MenuBar, Switch::StatusBar, Switch::SystemTitleBar],
                ),
            ],
            Self::Editing => &[
                (
                    "BESIDE THE TEXT",
                    &[Switch::LineNumbers, Switch::ParagraphBars],
                ),
                (
                    "TABLES",
                    &[Switch::TableGuides, Switch::TableSettingsInTables],
                ),
                ("COMMENTS", &[Switch::Comments, Switch::ResolvedComments]),
                ("SETTINGS PANEL", &[Switch::PanelFollowsCursor]),
                ("PASTING", &[Switch::PasteKeepsLook]),
            ],
            Self::DistractionFree => &[(
                "WHILE WRITING",
                &[Switch::TypewriterScrolling, Switch::DimOtherParagraphs],
            )],
            Self::Extensions => &[],
            Self::Start => &[(
                "WHEN ODIST STARTS",
                &[Switch::WelcomeScreen, Switch::UpdateCheck],
            )],
            Self::Author => &[("YOUR DETAILS", &[])],
        }
    }
}

type Group = (&'static str, &'static [Switch]);

const fn label(switch: Switch) -> &'static str {
    match switch {
        Switch::MenuBar => "Menu bar",
        Switch::StatusBar => "Status bar",
        Switch::SystemTitleBar => "System title bar",
        Switch::WhitePages => "Dark pages",
        Switch::LineNumbers => "Line numbers",
        Switch::RelativeLineNumbers => "Relative line numbers",
        Switch::ParagraphBars => "Paragraph bars",
        Switch::TableGuides => "Table guides",
        Switch::TableSettingsInTables => "Automatic table settings",
        Switch::PanelFollowsCursor => "Settings follow cursor",
        Switch::PasteKeepsLook => "Always keep original look",
        Switch::TypewriterScrolling => "Typewriter scrolling",
        Switch::DimOtherParagraphs => "Dim other paragraphs",
        Switch::Comments => "Comments",
        Switch::ResolvedComments => "Resolved comments",
        Switch::ReviewExtension => "Review",
        Switch::RevisionsExtension => "Revisions",
        Switch::VimExtension => "Vim Mode",
        Switch::Vim => "Vim mode",
        Switch::VimKeyHints => "Key hints",
        Switch::VimDisplayLines => "Move by screen lines",
        Switch::WelcomeScreen => "Show the welcome screen",
        Switch::UpdateCheck => "Look for a new version",
    }
}

const fn extension_of(switch: Switch) -> Option<Switch> {
    match switch {
        Switch::Comments | Switch::ResolvedComments => Some(Switch::ReviewExtension),
        _ => None,
    }
}

const fn needed_by(switch: Switch) -> Option<Switch> {
    match switch {
        Switch::ParagraphBars => Some(Switch::LineNumbers),
        Switch::RelativeLineNumbers => Some(Switch::LineNumbers),
        Switch::ResolvedComments => Some(Switch::Comments),
        _ => None,
    }
}

pub enum PreferencesEvent {
    Switched(Switch),
    LightOrDark(LightOrDark),
    Palette(&'static str),
    SwitchQuiet,
    Closed,
}

pub struct PreferencesDialog {
    project: Entity<Project>,
    is_quiet: bool,
    topic: Topic,
    palettes: Entity<SelectState<Choices>>,
    author: Entity<InputState>,
    installed: Entity<InstalledList>,
    container: FocusHandle,
    list: FocusHandle,
    light_or_dark: FocusHandle,
    switches: Vec<(Switch, FocusHandle)>,
    quiet: FocusHandle,
    done: FocusHandle,
    scroll: ScrollHandle,
    _changes: [Subscription; 2],
}

impl EventEmitter<PreferencesEvent> for PreferencesDialog {}

impl PreferencesDialog {
    pub fn new(
        project: Entity<Project>,
        topic: Topic,
        is_quiet: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let names = PALETTES.iter().map(|palette| palette.label);
        let palettes = named_choices(names, chosen_palette(&project, cx), window, cx);
        let name = project.read(cx).author_name();
        let author = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Your name")
                .default_value(name)
        });
        let changes = [
            cx.subscribe(&palettes, |_, _, event, cx| {
                if let SelectEvent::Confirm(Some(index)) = event
                    && let Some(palette) = PALETTES.get(*index)
                {
                    cx.emit(PreferencesEvent::Palette(palette.id));
                }
            }),
            cx.subscribe(&author, |dialog, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    dialog.keep_author(cx);
                }
            }),
        ];
        let installed = cx.new(|cx| InstalledList::new(project.clone(), cx));
        Self {
            project,
            is_quiet,
            topic,
            palettes,
            author,
            installed,
            container: cx.focus_handle(),
            list: cx.focus_handle().tab_stop(true),
            light_or_dark: cx.focus_handle().tab_stop(true),
            switches: Switch::ALL.map(|switch| (switch, cx.focus_handle())).into(),
            quiet: cx.focus_handle(),
            done: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            _changes: changes,
        }
    }

    fn keep_author(&self, cx: &mut App) {
        let name = self.author.read(cx).value();
        if let Some(settings) = self.project.read(cx).settings() {
            settings.set_author_name(&name);
            let writer = Writer {
                id: settings.author_id(),
                name: settings.author_name(),
            };
            cx.set_global(writer);
        }
    }

    fn is_on(&self, switch: Switch, cx: &App) -> bool {
        let settings = self.project.read(cx).settings();
        settings.is_some_and(|settings| settings.is_in_use(switch))
    }

    fn show(&mut self, topic: Topic, cx: &mut Context<Self>) {
        if self.topic != topic {
            self.topic = topic;
            self.scroll.set_offset(gpui::Point::default());
            cx.notify();
        }
    }

    fn step(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let last = Topic::ALL.len() - 1;
        let shown = Topic::ALL.iter().position(|topic| *topic == self.topic);
        let shown = shown.unwrap_or(0);
        let next = match event.keystroke.key.as_str() {
            "down" => (shown + 1).min(last),
            "up" => shown.saturating_sub(1),
            "home" => 0,
            "end" => last,
            _ => return,
        };
        cx.stop_propagation();
        self.show(Topic::ALL[next], cx);
    }

    fn chosen_light_or_dark(&self, cx: &App) -> LightOrDark {
        let settings = self.project.read(cx).settings();
        settings.map_or_else(LightOrDark::default, |settings| settings.light_or_dark())
    }

    fn step_light_or_dark(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let chosen = self.chosen_light_or_dark(cx);
        let chosen = LIGHT_OR_DARK.iter().position(|(one, _)| *one == chosen);
        let chosen = chosen.unwrap_or(0);
        let next = match event.keystroke.key.as_str() {
            "right" | "down" => (chosen + 1).min(LIGHT_OR_DARK.len() - 1),
            "left" | "up" => chosen.saturating_sub(1),
            _ => return,
        };
        cx.stop_propagation();
        if next != chosen {
            cx.emit(PreferencesEvent::LightOrDark(LIGHT_OR_DARK[next].0));
        }
    }

    fn topics(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = Theme::of(cx);
        let is_focused = self.list.is_focused(window);
        let mut rows = Vec::new();
        for topic in Topic::ALL {
            let is_shown = topic == self.topic;
            let title = topic.title();
            let row = div()
                .id(title)
                .debug_selector(move || format!("preferences-{title}"))
                .role(Role::Tab)
                .aria_label(title)
                .aria_selected(is_shown)
                .when(is_shown, StatefulInteractiveElement::aria_active_descendant)
                .flex_none()
                .h(px(ROW))
                .px(px(10.0))
                .flex()
                .items_center()
                .rounded(RADIUS)
                .border_1()
                .border_color(if is_shown && is_focused {
                    theme.accent
                } else {
                    theme.border.opacity(0.0)
                })
                .map(|row| {
                    if is_shown {
                        row.bg(theme.accent_soft).text_color(theme.accent)
                    } else {
                        row.hover(|style| style.bg(theme.hover))
                    }
                })
                .child(title)
                .on_click(cx.listener(move |dialog, _, window, cx| {
                    dialog.show(topic, cx);
                    window.focus(&dialog.list, cx);
                }));
            rows.push(row.into_any_element());
        }
        rows
    }

    fn switch(&self, switch: Switch, focus: &FocusHandle, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::of(cx);
        let is_named_by_opposite = switch == Switch::WhitePages;
        let is_on = self.is_on(switch, cx) != is_named_by_opposite;
        let is_enabled = needed_by(switch).is_none_or(|needed| self.is_on(needed, cx));
        let name = label(switch);
        let keys = switch.command();
        let keys = keys.map(|command| cx.global::<Keys>().shown_for(command));
        let row = div()
            .id(name)
            .debug_selector(move || format!("preference-{name}"))
            .role(Role::CheckBox)
            .aria_label(name)
            .aria_toggled(Toggled::from(is_on))
            .track_focus(&focus.clone().tab_stop(is_enabled))
            .p(px(8.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            .rounded(RADIUS)
            .border_1()
            .border_color(theme.border.opacity(0.0))
            .focus(|style| style.border_color(theme.accent))
            .child(tick_mark(is_on, cx))
            .child(div().flex_1().min_w_0().child(name))
            .children(keys.map(|keys| {
                div()
                    .flex_none()
                    .text_size(SMALL_FONT_SIZE)
                    .text_color(theme.muted)
                    .child(keys)
            }));
        let command = switch.command().and_then(Command::find);
        let row = row.when_some(
            command.and_then(Command::explanation),
            |row, explanation| {
                row.tooltip(move |window, cx| Tooltip::new(explanation).build(window, cx))
            },
        );
        if is_enabled {
            row.hover(|style| style.bg(theme.hover))
                .on_click(
                    cx.listener(move |_, _, _, cx| cx.emit(PreferencesEvent::Switched(switch))),
                )
                .a11y_disabled(false)
                .into_any_element()
        } else {
            row.opacity(DISABLED_OPACITY)
                .a11y_disabled(true)
                .into_any_element()
        }
    }

    fn labelled(name: &'static str, content: impl IntoElement) -> gpui::Div {
        div()
            .px(px(8.0))
            .py(px(4.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(div().flex_none().w(px(LABEL_WIDTH)).child(name))
            .child(content)
    }

    fn colours(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::of(cx);
        let chosen = self.chosen_light_or_dark(cx);
        let is_focused = self.light_or_dark.is_focused(window);
        let mut choices = Vec::new();
        for (choice, name) in LIGHT_OR_DARK {
            let is_chosen = choice == chosen;
            let shown = div()
                .id(name)
                .debug_selector(move || format!("preference-{name}"))
                .role(Role::RadioButton)
                .aria_label(name)
                .aria_toggled(Toggled::from(is_chosen))
                .when(
                    is_chosen,
                    StatefulInteractiveElement::aria_active_descendant,
                )
                .h(FIELD_HEIGHT)
                .px(px(14.0))
                .flex()
                .items_center()
                .rounded(RADIUS)
                .border_1()
                .border_color(if is_chosen && is_focused {
                    theme.accent
                } else {
                    theme.border
                })
                .map(|shown| {
                    if is_chosen {
                        shown.bg(theme.accent_soft).text_color(theme.accent)
                    } else {
                        shown.bg(theme.control).hover(|style| style.bg(theme.hover))
                    }
                })
                .child(name)
                .on_click(cx.listener(move |dialog, _, window, cx| {
                    window.focus(&dialog.light_or_dark, cx);
                    cx.emit(PreferencesEvent::LightOrDark(choice));
                }));
            choices.push(shown);
        }
        let light_or_dark = div()
            .id("light-or-dark")
            .role(Role::RadioGroup)
            .aria_label("Light or dark")
            .track_focus(&self.light_or_dark)
            .on_key_down(cx.listener(Self::step_light_or_dark))
            .flex()
            .gap(px(6.0))
            .children(choices)
            .a11y_disabled(false);
        let palettes = choice_field(&self.palettes, "preferences-", "Colour scheme", true, cx);
        div()
            .flex()
            .flex_col()
            .child(Self::labelled(
                "Colour scheme",
                div().w(px(CHOICE_WIDTH)).child(palettes),
            ))
            .child(Self::labelled("Light or dark", light_or_dark))
            .into_any_element()
    }

    fn author(&self, window: &Window, cx: &App) -> AnyElement {
        let input = Input::new(&self.author).aria_label("Your name");
        let shown = field(&self.author, input, window, cx).debug_selector(|| "author-name".into());
        Self::labelled("Name", div().flex().w(px(NAME_WIDTH)).child(shown)).into_any_element()
    }

    fn quiet_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let label = if self.is_quiet {
            "Leave distraction-free mode"
        } else {
            "Start distraction-free mode"
        };
        let keys = cx.global::<Keys>().shown_for(SWITCH_QUIET);
        let start = button("switch-quiet", label, &self.quiet, cx)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(PreferencesEvent::SwitchQuiet)))
            .a11y_disabled(false);
        div()
            .p(px(8.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(start)
            .child(
                div()
                    .text_size(SMALL_FONT_SIZE)
                    .text_color(Theme::of(cx).muted)
                    .child(keys),
            )
            .into_any_element()
    }

    fn extensions(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut shown = vec![section("NATIVE", cx)];
        for extension in INCLUDED_EXTENSIONS {
            shown.extend(self.wanted(extension.switch, cx));
        }
        shown.push(self.installed.clone().into_any_element());
        shown
    }

    fn wanted(&self, wanted: Switch, cx: &mut Context<Self>) -> Option<AnyElement> {
        let mut known = self.switches.iter();
        let (switch, focus) = known.find(|(switch, _)| *switch == wanted)?;
        Some(self.switch(*switch, focus, cx))
    }

    fn groups(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut shown = Vec::new();
        for (index, (title, switches)) in self.topic.groups().iter().enumerate() {
            let mut extensions = switches.iter().filter_map(|switch| extension_of(*switch));
            if !extensions.all(|extension| self.is_on(extension, cx)) {
                continue;
            }
            shown.push(section(*title, cx));
            match self.topic {
                Topic::Appearance if index == 0 => shown.push(self.colours(window, cx)),
                Topic::Author => shown.push(self.author(window, cx)),
                _ => {}
            }
            for wanted in *switches {
                shown.extend(self.wanted(*wanted, cx));
            }
        }
        match self.topic {
            Topic::DistractionFree => shown.push(self.quiet_button(cx)),
            Topic::Extensions => shown.extend(self.extensions(cx)),
            _ => {}
        }
        shown
    }

    fn left_side(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let list = div()
            .id("preferences-topics")
            .role(Role::TabList)
            .aria_label("Pages")
            .track_focus(&self.list)
            .on_key_down(cx.listener(Self::step))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .children(self.topics(window, cx))
            .a11y_disabled(false);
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
            .child(heading("Preferences"))
            .child(list)
            .into_any_element()
    }

    fn right_side(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let form = div()
            .id("preferences-form")
            .size_full()
            .track_scroll(&self.scroll)
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .children(self.groups(window, cx));
        let done = button("done", "Done", &self.done, cx)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(PreferencesEvent::Closed)))
            .a11y_disabled(false);
        let title = self.topic.title();
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .p(px(14.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .flex_none()
                    .debug_selector(move || format!("preferences-title-{title}"))
                    .child(heading(title)),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(form)
                    .vertical_scrollbar(&self.scroll),
            )
            .child(div().flex_none().flex().justify_end().child(done))
            .into_any_element()
    }
}

fn chosen_palette(project: &Entity<Project>, cx: &App) -> usize {
    let chosen = Palette::chosen(project.read(cx).settings()).id;
    let mut known = PALETTES.iter();
    known
        .position(|palette| palette.id == chosen)
        .unwrap_or_default()
}

impl Focusable for PreferencesDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.list.clone()
    }
}

impl Render for PreferencesDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        show_choice(
            &self.palettes,
            chosen_palette(&self.project, cx),
            window,
            cx,
        );
        let room = window.viewport_size();
        let width = (f32::from(room.width) - AROUND).min(WIDTH);
        let height = (f32::from(room.height) - AROUND).min(HEIGHT);
        styled_frame(width, cx)
            .role(Role::Dialog)
            .aria_label("Preferences")
            .debug_selector(|| "preferences-dialog".into())
            .h(px(height))
            .flex()
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(PreferencesEvent::Closed)))
            .child(self.left_side(window, cx))
            .child(self.right_side(window, cx))
            .focus_trap("preferences-dialog", &self.container)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPTIONS_OF_VIM: [Switch; 4] = [
        Switch::Vim,
        Switch::VimKeyHints,
        Switch::VimDisplayLines,
        Switch::RelativeLineNumbers,
    ];

    #[test]
    fn every_setting_is_on_exactly_one_page() {
        for switch in Switch::ALL {
            let groups = Topic::ALL.iter().flat_map(|topic| topic.groups());
            let places = groups.filter(|(_, switches)| switches.contains(&switch));
            let extensions = INCLUDED_EXTENSIONS
                .iter()
                .filter(|extension| extension.switch == switch);
            let is_in_the_list_of_its_button = OPTIONS_OF_VIM.contains(&switch);
            let count = places.count() + extensions.count();
            assert_eq!(
                count + usize::from(is_in_the_list_of_its_button),
                1,
                "{switch:?}"
            );
        }
    }
}
