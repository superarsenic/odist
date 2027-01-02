use super::button::{button, tick_mark};
use super::choice_row::{Face, Offered, choice_row, picture_of};
use super::chooser::{Chooser, ChooserEvent, FontOffer, Picked, shown_name};
use super::color_chooser::{ColorChooser, ColorEvent};
use super::color_mixer::{number_of, text_of};
use super::commands::WindowCommand;
use super::dialogs::{Dismiss, field, heading, styled_frame};
use super::fields::{DISABLED_OPACITY, section};
use super::installed_extensions::{EnablingAsked, InstalledList};
use super::key_list::{FileAsked, KeyList};
use super::menu_bar::below;
use super::quiet::SWITCH_QUIET;
use super::toolbar::icon;
use crate::editor::{Cursor, Writer};
use crate::files::Project;
use crate::keys::Keys;
use crate::platform::{backdrops, room_in};
use crate::theme::px;
use crate::theme::{
    ACCENT_OF_SCHEME, ACCENTS, Accent, OWN_ACCENT, PALETTES, Palette, Theme, small_font_size,
};
use crate::theme::{
    InterfaceFont, SYSTEM_FONT, field_height, in_units, row_height, space, visible_on,
};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render, Role, ScrollHandle,
    StatefulInteractiveElement, Styled, Subscription, Toggled, Window, div, prelude::FluentBuilder,
};
use gpui_base::A11yDisabledExt;
use gpui_component::FocusTrapElement;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::scroll::ScrollableElement;
use gpui_component::tooltip::Tooltip;
use odist_commands::Command;
use odist_core::ColorChoice;
use odist_workspace::{
    ComputerSettings, CursorColor, CursorShape, CursorThickness, INCLUDED_EXTENSIONS,
    InterfaceSize, InterfaceStyle, LightOrDark, Switch, Transparency, WindowBackground,
};
use std::{array, iter};

const WIDTH: f32 = 960.0;
const HEIGHT: f32 = 740.0;
const AROUND: f32 = 32.0;
const LIST_WIDTH: f32 = 230.0;
const ROW: f32 = 34.0;
const LABEL_WIDTH: f32 = 142.0;
const BELOW_THE_ACCENTS: f32 = 36.0;
const BELOW_THE_SCHEME: f32 = 70.0;
const SCHEMES_WIDTH: f32 = 450.0;
const NAME_WIDTH: f32 = 320.0;
const FONT_WIDTH: f32 = 260.0;
const BELOW_THE_FONT: f32 = 32.0;

const LIGHT_OR_DARK: [(LightOrDark, &str); 3] = [
    (LightOrDark::System, "Like the system"),
    (LightOrDark::Light, "Light"),
    (LightOrDark::Dark, "Dark"),
];

const SIZES: [(InterfaceSize, &str); 5] = [
    (InterfaceSize::Small, "Small"),
    (InterfaceSize::Normal, "Normal"),
    (InterfaceSize::Large, "Large"),
    (InterfaceSize::VeryLarge, "Very large"),
    (InterfaceSize::Largest, "Largest"),
];

const SHAPES: [(CursorShape, &str); 3] = [
    (CursorShape::Line, "Line"),
    (CursorShape::Block, "Block"),
    (CursorShape::Underline, "Underline"),
];

const THICKNESSES: [(CursorThickness, &str); 3] = [
    (CursorThickness::Thin, "Thin"),
    (CursorThickness::Normal, "Normal"),
    (CursorThickness::Thick, "Thick"),
];

const STYLES: [(InterfaceStyle, &str); 3] = [
    (InterfaceStyle::Standard, "Standard"),
    (InterfaceStyle::Blocky, "Blocky"),
    (InterfaceStyle::Round, "Round"),
];

const BACKGROUNDS: [(WindowBackground, &str); 3] = [
    (WindowBackground::Solid, "Solid"),
    (WindowBackground::Tinted, "Tinted"),
    (WindowBackground::Translucent, "Translucent"),
];

const TRANSPARENCIES: [(Transparency, &str); 4] = [
    (Transparency::Low, "Low"),
    (Transparency::Medium, "Medium"),
    (Transparency::High, "High"),
    (Transparency::Highest, "Highest"),
];

#[derive(Clone, Copy)]
enum Field {
    Size,
    Scheme,
    LightOrDark,
    Accent,
    Style,
    Background,
    Transparency,
    Shape,
    Thickness,
    CursorColor,
}

impl Field {
    const COUNT: usize = 10;

    const fn name(self) -> &'static str {
        match self {
            Self::Size => "Interface size",
            Self::Scheme => "Colour scheme",
            Self::LightOrDark => "Light or dark",
            Self::Accent => "Accent colour",
            Self::Style => "Interface style",
            Self::Background => "Window background",
            Self::Transparency => "Transparency",
            Self::Shape => "Shape",
            Self::Thickness => "Thickness",
            Self::CursorColor => "Colour",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Topic {
    Appearance,
    Editing,
    DistractionFree,
    Keys,
    Extensions,
    Start,
    Author,
}

impl Topic {
    const ALL: [Self; 7] = [
        Self::Appearance,
        Self::Editing,
        Self::DistractionFree,
        Self::Keys,
        Self::Extensions,
        Self::Start,
        Self::Author,
    ];

    const fn title(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::Editing => "Editing",
            Self::DistractionFree => "Distraction-free",
            Self::Keys => "Key bindings",
            Self::Extensions => "Extensions",
            Self::Start => "Start",
            Self::Author => "Author",
        }
    }

    const fn groups(self) -> &'static [Group] {
        match self {
            Self::Appearance => &[
                ("TEXT AND SIZE", &[Switch::Compact]),
                ("COLOURS", &[Switch::WhitePages, Switch::MetallicColors]),
                (
                    "WINDOW",
                    &[
                        Switch::StrongBorders,
                        Switch::MenuBar,
                        Switch::Toolbar,
                        Switch::Ruler,
                        Switch::StatusBar,
                    ],
                ),
            ],
            Self::Editing => &[
                ("CURSOR", &[Switch::CursorBlinks]),
                (
                    "BESIDE THE TEXT",
                    &[Switch::LineNumbers, Switch::ParagraphBars],
                ),
                ("PAGES", &[Switch::FacingPages, Switch::FirstPageAlone]),
                (
                    "TABLES",
                    &[Switch::TableGuides, Switch::TableSettingsInTables],
                ),
                ("SPELLING", &[Switch::Spelling]),
                ("COMMENTS", &[Switch::Comments, Switch::ResolvedComments]),
                ("SETTINGS PANEL", &[Switch::PanelFollowsCursor]),
                ("TYPING", &[Switch::MarkdownShortcuts]),
                ("PASTING", &[Switch::PasteKeepsLook]),
            ],
            Self::DistractionFree => &[(
                "WHILE WRITING",
                &[Switch::TypewriterScrolling, Switch::DimOtherParagraphs],
            )],
            Self::Keys | Self::Extensions => &[],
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
        Switch::Compact => "Compact",
        Switch::CursorBlinks => "Blinking",
        Switch::Toolbar => "Toolbar",
        Switch::Ruler => "Ruler",
        Switch::StatusBar => "Status bar",
        Switch::WhitePages => "Dark pages",
        Switch::MetallicColors => "Metallic colours",
        Switch::StrongBorders => "Strong borders",
        Switch::FacingPages => "Facing pages",
        Switch::FirstPageAlone => "First page on the right",
        Switch::LineNumbers => "Line numbers",
        Switch::RelativeLineNumbers => "Relative line numbers",
        Switch::ParagraphBars => "Paragraph bars",
        Switch::TableGuides => "Table guides",
        Switch::TableSettingsInTables => "Automatic table settings",
        Switch::PanelFollowsCursor => "Settings follow cursor",
        Switch::MarkdownShortcuts => "Markdown shortcuts",
        Switch::PasteKeepsLook => "Always keep original look",
        Switch::TypewriterScrolling => "Typewriter scrolling",
        Switch::DimOtherParagraphs => "Dim other paragraphs",
        Switch::Spelling => "Check spelling",
        Switch::Comments => "Comments",
        Switch::ResolvedComments => "Resolved comments",
        Switch::ReviewExtension => "Review",
        Switch::RevisionsExtension => "Revisions",
        Switch::TagsExtension => "Tags",
        Switch::TtrpgExtension => "TTRPG",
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
        Switch::FirstPageAlone => Some(Switch::FacingPages),
        _ => None,
    }
}

#[derive(Clone, Copy)]
pub enum PreferencesEvent {
    Switched(Switch),
    LightOrDark(LightOrDark),
    Run(WindowCommand),
    OwnAccent(u32),
    OwnCursor(u32),
    Font,
    SwitchQuiet,
    EnableCommunity,
    Closed,
}

struct Picker {
    colors: Entity<ColorChooser>,
    _answer: Subscription,
}

pub struct PreferencesDialog {
    project: Entity<Project>,
    is_quiet: bool,
    topic: Topic,
    author: Entity<InputState>,
    picker: Option<Picker>,
    scheme: FocusHandle,
    font: FocusHandle,
    fonts: Option<(Entity<Chooser>, Subscription)>,
    files: [FocusHandle; 2],
    shows_schemes: bool,
    installed: Entity<InstalledList>,
    keys: Entity<KeyList>,
    container: FocusHandle,
    list: FocusHandle,
    choices: [FocusHandle; Field::COUNT],
    switches: Vec<(Switch, FocusHandle)>,
    quiet: FocusHandle,
    done: FocusHandle,
    scroll: ScrollHandle,
    _change: Subscription,
    _enabling: Subscription,
    _files: Subscription,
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
        let name = project.read(cx).author_name();
        let author = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Your name")
                .default_value(name)
        });
        let change = cx.subscribe(&author, |dialog, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                dialog.keep_author(cx);
            }
        });
        let installed = cx.new(|cx| InstalledList::new(project.clone(), cx));
        let enabling = cx.subscribe(&installed, |_, _, _: &EnablingAsked, cx| {
            cx.emit(PreferencesEvent::EnableCommunity);
        });
        let settings = project.read(cx).settings();
        let uses_vim = settings.is_some_and(|settings| settings.is_in_use(Switch::VimExtension));
        let keys = cx.new(|cx| KeyList::new(project.clone(), uses_vim, window, cx));
        let opening = cx.subscribe(&keys, |_, _, asked: &FileAsked, cx| {
            cx.emit(PreferencesEvent::Run(asked.0));
        });
        Self {
            project,
            is_quiet,
            topic,
            author,
            picker: None,
            scheme: cx.focus_handle(),
            font: cx.focus_handle(),
            fonts: None,
            files: [(); 2].map(|()| cx.focus_handle()),
            shows_schemes: false,
            installed,
            keys,
            container: cx.focus_handle(),
            list: cx.focus_handle().tab_stop(true),
            choices: array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            switches: Switch::ALL.map(|switch| (switch, cx.focus_handle())).into(),
            quiet: cx.focus_handle(),
            done: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            _change: change,
            _enabling: enabling,
            _files: opening,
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
                .h(px(row_height(ROW)))
                .px(px(10.0))
                .flex()
                .items_center()
                .rounded(theme.radius)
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
            .min_h(px(row_height(ROW)))
            .px(px(8.0))
            .flex()
            .items_center()
            .gap(space(10.0))
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border.opacity(0.0))
            .focus(|style| style.border_color(theme.accent))
            .child(tick_mark(is_on, cx))
            .child(div().flex_1().min_w_0().child(name))
            .children(keys.map(|keys| {
                div()
                    .flex_none()
                    .text_size(small_font_size())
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
            .gap(space(10.0))
            .child(div().flex_none().w(px(LABEL_WIDTH)).child(name))
            .child(content)
    }

    fn choose(
        &self,
        field: Field,
        offered: Vec<Offered<PreferencesEvent>>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = field.name();
        let focus = &self.choices[field as usize];
        Self::labelled(name, choice_row(name, offered, focus, window, cx)).into_any_element()
    }

    fn switch_schemes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shows_schemes = !self.shows_schemes;
        let focus = if self.shows_schemes {
            &self.choices[Field::Scheme as usize]
        } else {
            &self.scheme
        };
        window.focus(focus, cx);
        cx.notify();
    }

    fn schemes(
        &self,
        offered: Vec<Offered<PreferencesEvent>>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = Theme::of(cx);
        let name = Field::Scheme.name();
        let chosen = offered.iter().find(|offered| offered.is_chosen);
        let picture = chosen.and_then(|chosen| match &chosen.face {
            Face::Scheme(scheme) => Some(picture_of(scheme, theme.small_radius)),
            _ => None,
        });
        let label = chosen.map_or("", |chosen| chosen.name);
        let popup = self.shows_schemes.then(|| {
            let focus = &self.choices[Field::Scheme as usize];
            let cards = div()
                .debug_selector(|| "schemes".into())
                .occlude()
                .w(px(SCHEMES_WIDTH))
                .p(space(10.0))
                .rounded(theme.popup_radius)
                .border_1()
                .border_color(theme.border)
                .bg(theme.popup)
                .shadow_lg()
                .on_key_down(cx.listener(|dialog, event: &KeyDownEvent, window, cx| {
                    if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                        cx.stop_propagation();
                        dialog.switch_schemes(window, cx);
                    }
                }))
                .on_mouse_down_out(cx.listener(|dialog, _, window, cx| {
                    cx.stop_propagation();
                    dialog.switch_schemes(window, cx);
                }))
                .child(choice_row(name, offered, focus, window, cx));
            below(BELOW_THE_SCHEME, cards)
        });
        let button = div()
            .id("scheme")
            .debug_selector(|| "scheme".into())
            .role(Role::Button)
            .aria_label(format!("{name}: {label}"))
            .aria_expanded(self.shows_schemes)
            .track_focus(&self.scheme.clone().tab_stop(true))
            .p(px(4.0))
            .pr(px(10.0))
            .flex()
            .items_center()
            .gap(space(10.0))
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.control)
            .hover(|style| style.bg(theme.hover))
            .focus(|style| style.border_color(theme.accent))
            .children(picture)
            .child(label)
            .child(icon("chevronDown", 12.0, theme.muted))
            .on_click(cx.listener(|dialog, _, window, cx| {
                if !dialog.shows_schemes {
                    dialog.switch_schemes(window, cx);
                }
            }))
            .a11y_disabled(false);
        let shown = div().relative().child(button).children(popup);
        Self::labelled(name, shown).into_any_element()
    }

    pub fn mix_accent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = self.project.read(cx).settings();
        let own = settings.and_then(ComputerSettings::own_accent);
        self.mix(Field::Accent, own, PreferencesEvent::OwnAccent, window, cx);
    }

    pub fn mix_cursor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = self.project.read(cx).settings();
        let own = settings.and_then(ComputerSettings::own_cursor_color);
        self.mix(
            Field::CursorColor,
            own,
            PreferencesEvent::OwnCursor,
            window,
            cx,
        );
    }

    fn mix(
        &mut self,
        field: Field,
        own: Option<u32>,
        picked: fn(u32) -> PreferencesEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (topic, title) = match field {
            Field::CursorColor => (Topic::Editing, "Cursor colour"),
            _ => (Topic::Appearance, "Accent colour"),
        };
        self.show(topic, cx);
        let own = own.and_then(|own| ColorChoice::from_text(&text_of(own)));
        let colors = cx.new(|cx| ColorChooser::mixing(title, own, window, cx));
        window.focus(&colors.focus_handle(cx), cx);
        let answer = cx.subscribe_in(&colors, window, move |dialog, _, event, window, cx| {
            dialog.picker = None;
            window.focus(&dialog.choices[field as usize], cx);
            if let ColorEvent::Picked(Some(color)) = event
                && let Some(color) = number_of(*color)
            {
                cx.emit(picked(color));
            }
            cx.notify();
        });
        self.picker = Some(Picker {
            colors,
            _answer: answer,
        });
        cx.notify();
    }

    fn choose_mixed(
        &self,
        field: Field,
        offered: Vec<Offered<PreferencesEvent>>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let picker = self.picker.as_ref().map(|picker| {
            let place = div().absolute().top_0().left(px(LABEL_WIDTH));
            place.child(below(BELOW_THE_ACCENTS, picker.colors.clone()))
        });
        div()
            .relative()
            .child(self.choose(field, offered, window, cx))
            .children(picker)
            .into_any_element()
    }

    pub fn offer_fonts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show(Topic::Appearance, cx);
        let InterfaceFont(current) = InterfaceFont::of(cx);
        let offer = FontOffer::for_interface(self.project.read(cx), &current);
        let fonts = cx.new(|cx| Chooser::fonts(offer, window, cx));
        window.focus(&fonts.focus_handle(cx), cx);
        let answer = cx.subscribe_in(&fonts, window, |dialog, _, event, window, cx| {
            dialog.fonts = None;
            window.focus(&dialog.font, cx);
            if let ChooserEvent::Picked(Picked::Font(family)) = event {
                let family = Some(&**family).filter(|family| *family != SYSTEM_FONT);
                if let Some(settings) = dialog.project.read(cx).settings() {
                    settings.set_interface_font(family);
                }
                cx.emit(PreferencesEvent::Font);
            }
            cx.notify();
        });
        self.fonts = Some((fonts, answer));
        cx.notify();
    }

    fn text_and_size(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::of(cx);
        let InterfaceFont(family) = InterfaceFont::of(cx);
        let label = shown_name(&family).to_owned();
        let popup = self.fonts.as_ref();
        let popup = popup.map(|(fonts, _)| below(BELOW_THE_FONT, fonts.clone()));
        let button = div()
            .id("interface-font")
            .debug_selector(|| "interface-font".into())
            .role(Role::Button)
            .aria_label(format!("Interface font: {label}"))
            .aria_expanded(self.fonts.is_some())
            .track_focus(&self.font.clone().tab_stop(true))
            .w(px(FONT_WIDTH))
            .h(field_height())
            .px(px(10.0))
            .flex()
            .items_center()
            .gap(space(10.0))
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.control)
            .hover(|style| style.bg(theme.hover))
            .focus(|style| style.border_color(theme.accent))
            .child(div().flex_1().min_w_0().truncate().child(label))
            .child(icon("chevronDown", 12.0, theme.muted))
            .on_click(cx.listener(|dialog, _, window, cx| {
                if dialog.fonts.is_none() {
                    dialog.offer_fonts(window, cx);
                }
            }))
            .a11y_disabled(false);
        let font = div().relative().child(button).children(popup);
        div()
            .flex()
            .flex_col()
            .child(Self::labelled("Interface font", font))
            .child(self.sizes(window, cx))
            .into_any_element()
    }

    fn cursor(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let settings = self.project.read(cx).settings();
        let theme = Theme::of(cx);
        let page = theme.page_colors(true);
        let chosen = settings.map(ComputerSettings::cursor_shape);
        let chosen = chosen.unwrap_or_default();
        let shapes = SHAPES.map(|(shape, name)| Offered {
            name,
            face: Face::Word(theme.radius),
            is_chosen: shape == chosen,
            is_possible: true,
            asks: PreferencesEvent::Run(WindowCommand::ShapeCursor(shape)),
        });
        let chosen = settings.map(ComputerSettings::cursor_thickness);
        let chosen = chosen.unwrap_or_default();
        let thicknesses = THICKNESSES.map(|(thickness, name)| Offered {
            name,
            face: Face::Word(theme.radius),
            is_chosen: thickness == chosen,
            is_possible: true,
            asks: PreferencesEvent::Run(WindowCommand::ThickenCursor(thickness)),
        });
        let cursor = Cursor::of(cx);
        let own = cursor.own_color;
        let own = own.map_or(theme.accent, |own| visible_on(own, theme.popup));
        let colors = [
            (CursorColor::Accent, "Accent", Face::Color(page.accent)),
            (CursorColor::Text, "Text", Face::Color(page.text)),
            (CursorColor::Own, "Your own colour", Face::OwnColor(own)),
        ];
        let colors = colors.map(|(color, name, face)| Offered {
            name,
            face,
            is_chosen: color == cursor.color,
            is_possible: true,
            asks: PreferencesEvent::Run(WindowCommand::ColorCursor(color)),
        });
        div()
            .flex()
            .flex_col()
            .child(self.choose(Field::Shape, shapes.into(), window, cx))
            .child(self.choose(Field::Thickness, thicknesses.into(), window, cx))
            .child(self.choose_mixed(Field::CursorColor, colors.into(), window, cx))
            .into_any_element()
    }

    fn colours(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let settings = self.project.read(cx).settings();
        let is_dark = Theme::of(cx).is_dark;
        let has_white_pages = settings.is_some_and(|settings| settings.is_on(Switch::WhitePages));
        let scheme = Palette::chosen(settings);
        let accent = Accent::chosen(settings);
        let light_or_dark = settings.map(ComputerSettings::light_or_dark);
        let light_or_dark = light_or_dark.unwrap_or_default();
        let radius = Theme::of(cx).radius;
        let schemes = PALETTES.iter().map(|palette| {
            let look = Theme::accented(palette, accent.as_ref(), is_dark, has_white_pages);
            Offered {
                name: palette.label,
                face: Face::Scheme(Box::new(look)),
                is_chosen: palette.id == scheme.id,
                is_possible: true,
                asks: PreferencesEvent::Run(WindowCommand::ChoosePalette(palette.id)),
            }
        });
        let schemes = schemes.collect();
        let lights = LIGHT_OR_DARK.map(|(choice, name)| Offered {
            name,
            face: Face::Word(radius),
            is_chosen: choice == light_or_dark,
            is_possible: true,
            asks: PreferencesEvent::LightOrDark(choice),
        });
        let of_scheme = (ACCENT_OF_SCHEME, "Like the scheme", None);
        let accents = ACCENTS
            .iter()
            .map(|accent| (accent.id, accent.label, Some(*accent)));
        let own = settings.and_then(ComputerSettings::own_accent);
        let own = own.map(Accent::own);
        let is_own = accent.is_some_and(|accent| accent.id == OWN_ACCENT);
        let accents =
            iter::once(of_scheme)
                .chain(accents)
                .chain([(OWN_ACCENT, "Your own colour", own)]);
        let accents = accents.map(|(id, name, offered)| Offered {
            name,
            face: if id == OWN_ACCENT {
                Face::OwnColor(Theme::accented(scheme, offered.as_ref(), is_dark, false).accent)
            } else {
                Face::Color(Theme::accented(scheme, offered.as_ref(), is_dark, false).accent)
            },
            is_chosen: if id == OWN_ACCENT {
                is_own
            } else {
                offered == accent
            },
            is_possible: true,
            asks: PreferencesEvent::Run(if id == OWN_ACCENT {
                WindowCommand::MixAccent
            } else {
                WindowCommand::ChooseAccent(id)
            }),
        });
        let accents = accents.collect();
        div()
            .flex()
            .flex_col()
            .child(self.schemes(schemes, window, cx))
            .child(self.choose(Field::LightOrDark, lights.into(), window, cx))
            .child(self.choose_mixed(Field::Accent, accents, window, cx))
            .into_any_element()
    }

    fn sizes(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let settings = self.project.read(cx).settings();
        let size = settings.map(ComputerSettings::interface_size);
        let size = size.unwrap_or_default();
        let radius = Theme::of(cx).radius;
        let sizes = SIZES.map(|(choice, name)| Offered {
            name,
            face: Face::Word(radius),
            is_chosen: choice == size,
            is_possible: true,
            asks: PreferencesEvent::Run(WindowCommand::ChooseSize(choice)),
        });
        self.choose(Field::Size, sizes.into(), window, cx)
    }

    fn window_look(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let settings = self.project.read(cx).settings();
        let theme = Theme::of(cx);
        let style = settings.map(ComputerSettings::interface_style);
        let style = style.unwrap_or_default();
        let usual = Theme::new(&PALETTES[0], true, false);
        let styles = STYLES.map(|(choice, name)| Offered {
            name,
            face: Face::Word(usual.in_style(choice).radius),
            is_chosen: choice == style,
            is_possible: true,
            asks: PreferencesEvent::Run(WindowCommand::ChooseStyle(choice)),
        });
        let has_high_contrast = Palette::chosen(settings).is_high_contrast;
        let backgrounds = BACKGROUNDS.map(|(choice, name)| Offered {
            name,
            face: Face::Word(theme.radius),
            is_chosen: choice == theme.window,
            is_possible: choice == WindowBackground::Solid
                || !has_high_contrast && backdrops(cx).offers(choice, cx),
            asks: PreferencesEvent::Run(WindowCommand::ChooseBackground(choice)),
        });
        let transparency = settings.map(ComputerSettings::transparency);
        let transparency = transparency.unwrap_or_default();
        let is_translucent = theme.window == WindowBackground::Translucent;
        let transparencies = TRANSPARENCIES.map(|(choice, name)| Offered {
            name,
            face: Face::Word(theme.radius),
            is_chosen: choice == transparency,
            is_possible: true,
            asks: PreferencesEvent::Run(WindowCommand::ChooseTransparency(choice)),
        });
        div()
            .flex()
            .flex_col()
            .child(self.choose(Field::Style, styles.into(), window, cx))
            .child(self.choose(Field::Background, backgrounds.into(), window, cx))
            .children(
                is_translucent
                    .then(|| self.choose(Field::Transparency, transparencies.into(), window, cx)),
            )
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
            .p(space(8.0))
            .flex()
            .items_center()
            .gap(space(10.0))
            .child(start)
            .child(
                div()
                    .text_size(small_font_size())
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
                Topic::Appearance if index == 0 => shown.push(self.text_and_size(window, cx)),
                Topic::Appearance if index == 1 => shown.push(self.colours(window, cx)),
                Topic::Appearance => shown.push(self.window_look(window, cx)),
                Topic::Editing if index == 0 => shown.push(self.cursor(window, cx)),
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
            .p(space(14.0))
            .flex()
            .flex_col()
            .gap(space(8.0))
            .border_r_1()
            .border_color(Theme::of(cx).border)
            .child(heading("Preferences"))
            .child(list)
            .into_any_element()
    }

    fn right_side(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let shows_keys = self.topic == Topic::Keys;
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
        let files = [
            ("Import…", WindowCommand::ImportPreferences),
            ("Export…", WindowCommand::ExportPreferences),
        ];
        let files = array::from_fn::<_, 2, _>(|index| {
            let (label, command) = files[index];
            button(label, label, &self.files[index], cx)
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(PreferencesEvent::Run(command))))
                .a11y_disabled(false)
        });
        let title = self.topic.title();
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .p(space(14.0))
            .flex()
            .flex_col()
            .gap(space(10.0))
            .child(
                div()
                    .flex_none()
                    .debug_selector(move || format!("preferences-title-{title}"))
                    .child(heading(title)),
            )
            .child(div().relative().flex_1().min_h_0().map(|page| {
                if shows_keys {
                    page.child(self.keys.clone())
                } else {
                    page.child(form).vertical_scrollbar(&self.scroll)
                }
            }))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .gap(space(6.0))
                    .children(files)
                    .child(div().flex_1())
                    .child(done),
            )
            .into_any_element()
    }
}

impl Focusable for PreferencesDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.list.clone()
    }
}

impl Render for PreferencesDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.shows_schemes && !self.choices[Field::Scheme as usize].is_focused(window) {
            self.shows_schemes = false;
        }
        let room = room_in(window);
        let width = (in_units(room.width) - AROUND).min(WIDTH);
        let height = (in_units(room.height) - AROUND).min(HEIGHT);
        styled_frame(width, cx)
            .role(Role::Dialog)
            .aria_label("Preferences")
            .debug_selector(|| "preferences-dialog".into())
            .h(px(height))
            .flex()
            .on_action(cx.listener(|dialog, _: &Dismiss, window, cx| {
                if dialog.shows_schemes {
                    dialog.switch_schemes(window, cx);
                } else {
                    cx.emit(PreferencesEvent::Closed);
                }
            }))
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
