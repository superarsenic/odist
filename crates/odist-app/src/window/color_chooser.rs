use super::button::button;
use super::color_mixer::{ColorMixer, MixerEvent, WIDTH, number_of, text_of};
use super::dialogs::field;
use super::fields::section;
use crate::theme::{Theme, font_size};
use crate::theme::{px, space};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, Global,
    Hsla, InteractiveElement, IntoElement, KeyBinding, ParentElement, Render, Role,
    StatefulInteractiveElement, Styled, Subscription, Window, actions, canvas, div,
    prelude::FluentBuilder, rgb,
};
use gpui_base::A11yDisabledExt;
use gpui_component::input::Input;
use gpui_component::tooltip::Tooltip;
use odist_core::ColorChoice;

actions!(
    color_chooser,
    [
        NextColor,
        PreviousColor,
        PickColor,
        RemoveColor,
        NextPart,
        PreviousPart,
        Dismiss
    ]
);

const CONTEXT: &str = "OdistColors";
const SWATCH: f32 = 22.0;
const SWATCHES: &str = "OdistSwatches";
const PADDING: f32 = 10.0;
const LONGEST_CODE: usize = 7;

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("escape", Dismiss, Some(CONTEXT)),
        KeyBinding::new("right", NextColor, Some(SWATCHES)),
        KeyBinding::new("left", PreviousColor, Some(SWATCHES)),
        KeyBinding::new("enter", PickColor, Some(SWATCHES)),
        KeyBinding::new("space", PickColor, Some(SWATCHES)),
        KeyBinding::new("delete", RemoveColor, Some(SWATCHES)),
        KeyBinding::new("backspace", RemoveColor, Some(SWATCHES)),
        KeyBinding::new("tab", NextPart, Some(CONTEXT)),
        KeyBinding::new("shift-tab", PreviousPart, Some(CONTEXT)),
    ]);
}

pub enum ColorEvent {
    Picked(Option<ColorChoice>),
    Dismissed,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OwnColors(pub Vec<u32>);

impl Global for OwnColors {}

fn own_colors(cx: &App) -> Vec<u32> {
    cx.try_global::<OwnColors>()
        .map(|own| own.0.clone())
        .unwrap_or_default()
}

pub fn own_swatches(cx: &App) -> Vec<Swatch> {
    let swatch = |color: u32| Swatch {
        choice: ColorChoice::from_text(&text_of(color)),
        label: text_of(color),
        shown: Some(rgb(color).into()),
    };
    own_colors(cx).into_iter().map(swatch).collect()
}

#[derive(Clone, Debug)]
pub struct Swatch {
    pub choice: Option<ColorChoice>,
    pub label: String,
    pub shown: Option<Hsla>,
}

#[derive(Clone, Copy)]
enum Act {
    Mix,
    Save,
    Remove,
    Use,
}

pub struct ColorChooser {
    title: &'static str,
    ready: Vec<Swatch>,
    selected: usize,
    is_mixing: bool,
    focus: FocusHandle,
    buttons: [FocusHandle; 4],
    mixer: Entity<ColorMixer>,
    _changes: [Subscription; 2],
}

impl EventEmitter<ColorEvent> for ColorChooser {}

pub(super) fn is_part_of_code(text: &str) -> bool {
    let digits = text.strip_prefix('#').unwrap_or(text);
    text.len() <= LONGEST_CODE && digits.bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub(super) fn color_of_code(text: &str) -> Option<ColorChoice> {
    let digits = text.strip_prefix('#').unwrap_or(text);
    ColorChoice::from_text(&format!("#{digits}"))
}

impl ColorChooser {
    pub fn new(
        title: &'static str,
        swatches: Vec<Swatch>,
        current: Option<ColorChoice>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let own = own_swatches(cx);
        let selected = swatches
            .iter()
            .chain(&own)
            .position(|swatch| swatch.choice == current);
        let current = current.and_then(number_of);
        let mixer = cx.new(|cx| ColorMixer::new(current, window, cx));
        let changes = [
            cx.subscribe(&mixer, |_, _, event: &MixerEvent, cx| match event {
                MixerEvent::Changed => cx.notify(),
                MixerEvent::Entered(color) => {
                    let color = ColorChoice::from_text(&text_of(*color));
                    cx.emit(ColorEvent::Picked(color));
                }
            }),
            cx.observe_global::<OwnColors>(|chooser, cx| {
                let last = chooser.swatches(cx).len().saturating_sub(1);
                chooser.selected = chooser.selected.min(last);
                cx.notify();
            }),
        ];
        Self {
            title,
            ready: swatches,
            selected: selected.unwrap_or(0),
            is_mixing: false,
            focus: cx.focus_handle(),
            buttons: [(); 4].map(|()| cx.focus_handle()),
            mixer,
            _changes: changes,
        }
    }

    pub fn mixing(
        title: &'static str,
        current: Option<ColorChoice>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut chooser = Self::new(title, Vec::new(), current, window, cx);
        chooser.is_mixing = true;
        chooser
    }

    fn swatches(&self, cx: &App) -> Vec<Swatch> {
        let mut swatches = self.ready.clone();
        swatches.extend(own_swatches(cx));
        swatches
    }

    fn step(&mut self, forward: bool, cx: &mut Context<Self>) {
        let count = self.swatches(cx).len();
        if count > 0 {
            let by = if forward { 1 } else { count - 1 };
            self.selected = (self.selected + by) % count;
            cx.notify();
        }
    }

    fn pick(&self, index: usize, cx: &mut Context<Self>) {
        if let Some(swatch) = self.swatches(cx).get(index) {
            cx.emit(ColorEvent::Picked(swatch.choice));
        }
    }

    fn selected_own(&self, cx: &App) -> Option<usize> {
        let own = self.selected.checked_sub(self.ready.len())?;
        (own < own_colors(cx).len()).then_some(own)
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let color = self.mixer.read(cx).color();
        let mut own = own_colors(cx);
        let place = own.iter().position(|one| *one == color);
        let place = place.unwrap_or_else(|| {
            own.push(color);
            own.len() - 1
        });
        cx.set_global(OwnColors(own));
        self.selected = self.ready.len() + place;
        cx.notify();
    }

    fn remove(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(place) = self.selected_own(cx) {
            let mut own = own_colors(cx);
            own.remove(place);
            cx.set_global(OwnColors(own));
            window.focus(&self.first_stop(cx), cx);
        }
    }

    fn act(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        match act {
            Act::Mix => {
                self.is_mixing = !self.is_mixing;
                if self.is_mixing {
                    let [field, _] = self.mixer.read(cx).stops();
                    window.focus(&field, cx);
                }
                cx.notify();
            }
            Act::Save => self.save(cx),
            Act::Remove => self.remove(window, cx),
            Act::Use => {
                let color = text_of(self.mixer.read(cx).color());
                cx.emit(ColorEvent::Picked(ColorChoice::from_text(&color)));
            }
        }
    }

    fn acts(&self, cx: &App) -> Vec<Act> {
        let mut acts = Vec::new();
        if self.is_mixing {
            acts.extend([Act::Use, Act::Save]);
        }
        if self.selected_own(cx).is_some() {
            acts.push(Act::Remove);
        }
        acts
    }

    fn first_stop(&self, cx: &App) -> FocusHandle {
        if self.swatches(cx).is_empty() {
            let [field, _] = self.mixer.read(cx).stops();
            field
        } else {
            self.focus.clone()
        }
    }

    fn stops(&self, cx: &App) -> Vec<FocusHandle> {
        let mut stops = Vec::new();
        if !self.swatches(cx).is_empty() {
            stops.push(self.focus.clone());
        }
        let mixer = self.mixer.read(cx);
        stops.push(mixer.code().focus_handle(cx));
        stops.push(self.buttons[Act::Mix as usize].clone());
        if self.is_mixing {
            stops.extend(mixer.stops());
        }
        let acts = self.acts(cx).into_iter();
        stops.extend(acts.map(|act| self.buttons[act as usize].clone()));
        stops
    }

    fn go_on(&self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let stops = self.stops(cx);
        let at = stops.iter().position(|stop| stop.is_focused(window));
        let next = match (at, forward) {
            (Some(at), true) => (at + 1) % stops.len(),
            (Some(at), false) => (at + stops.len() - 1) % stops.len(),
            (None, _) => 0,
        };
        window.focus(&stops[next], cx);
        cx.notify();
    }

    fn button(&self, act: Act, cx: &mut Context<Self>) -> AnyElement {
        let label = match act {
            Act::Mix => "Picker",
            Act::Save => "Save",
            Act::Remove => "Remove",
            Act::Use => "Use",
        };
        let is_shown = matches!(act, Act::Mix) && self.is_mixing;
        let theme = Theme::of(cx);
        button(label, label, &self.buttons[act as usize], cx)
            .when(is_shown, |button| {
                button.bg(theme.accent_soft).text_color(theme.accent)
            })
            .on_click(cx.listener(move |chooser, _, window, cx| chooser.act(act, window, cx)))
            .a11y_disabled(false)
            .into_any_element()
    }

    fn swatch(
        &self,
        index: usize,
        swatch: &Swatch,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = Theme::of(cx);
        let is_selected = index == self.selected;
        let is_marked = is_selected && self.focus.is_focused(window);
        let label = swatch.label.clone();
        let (selector, hint) = (label.clone(), label.clone());
        div()
            .id(("swatch", index))
            .debug_selector(move || format!("swatch-{selector}"))
            .role(Role::ListBoxOption)
            .aria_label(label)
            .aria_selected(is_selected)
            .when(
                is_marked,
                StatefulInteractiveElement::aria_active_descendant,
            )
            .size(px(SWATCH))
            .rounded(theme.small_radius)
            .map(|swatch| {
                if is_selected {
                    swatch.border_2().border_color(theme.accent)
                } else {
                    swatch.border_1().border_color(theme.muted)
                }
            })
            .map(|shown| match swatch.shown {
                Some(color) => shown.bg(color),
                None => shown.child(struck_out(theme.muted)),
            })
            .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
            .on_click(cx.listener(move |chooser, _, _, cx| chooser.pick(index, cx)))
            .into_any_element()
    }
}

fn struck_out(color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let mut line = gpui::PathBuilder::stroke(px(1.0));
            line.move_to(bounds.bottom_left());
            line.line_to(bounds.top_right());
            if let Ok(line) = line.build() {
                window.paint_path(line, color);
            }
        },
    )
    .size_full()
}

impl Focusable for ColorChooser {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.first_stop(cx)
    }
}

impl Render for ColorChooser {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let mut ready = Vec::new();
        let mut own = Vec::new();
        for (index, swatch) in self.swatches(cx).iter().enumerate() {
            let shown = self.swatch(index, swatch, window, cx);
            if index < self.ready.len() {
                ready.push(shown);
            } else {
                own.push(shown);
            }
        }
        let row = |swatches: Vec<AnyElement>| {
            let row = div().flex().flex_wrap().gap(px(5.0));
            (!swatches.is_empty()).then(|| row.children(swatches))
        };
        let has_swatches = !ready.is_empty() || !own.is_empty();
        let own_title = (!own.is_empty()).then(|| section("YOUR COLOURS", cx));
        let (ready, own) = (row(ready), row(own));
        let swatches = div()
            .id("swatches")
            .key_context(SWATCHES)
            .role(Role::ListBox)
            .aria_label(self.title)
            .track_focus(&self.focus)
            .on_action(cx.listener(|chooser, _: &NextColor, _, cx| chooser.step(true, cx)))
            .on_action(cx.listener(|chooser, _: &PreviousColor, _, cx| {
                chooser.step(false, cx);
            }))
            .on_action(cx.listener(|chooser, _: &PickColor, _, cx| {
                chooser.pick(chooser.selected, cx);
            }))
            .on_action(cx.listener(|chooser, _: &RemoveColor, window, cx| {
                chooser.remove(window, cx);
            }))
            .flex()
            .flex_col()
            .gap(space(6.0))
            .children(ready)
            .children(own_title)
            .children(own);
        let code = self.mixer.read(cx).code().clone();
        let shown = Input::new(&code).aria_label("Colour code");
        let code = field(&code, shown, window, cx);
        let acts = self.acts(cx);
        let has_acts = !acts.is_empty();
        let mut buttons = Vec::new();
        for act in acts {
            buttons.push(self.button(act, cx));
        }
        let mix = self.button(Act::Mix, cx);
        div()
            .id("colors")
            .debug_selector(|| "colors".into())
            .role(Role::Dialog)
            .aria_label(self.title)
            .key_context(CONTEXT)
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(ColorEvent::Dismissed)))
            .on_action(cx.listener(|chooser, _: &NextPart, window, cx| {
                chooser.go_on(true, window, cx);
            }))
            .on_action(cx.listener(|chooser, _: &PreviousPart, window, cx| {
                chooser.go_on(false, window, cx);
            }))
            .on_mouse_down_out(cx.listener(|_, _, _, cx| cx.emit(ColorEvent::Dismissed)))
            .occlude()
            .w(px(WIDTH + 2.0 * PADDING + 2.0))
            .p(px(PADDING))
            .flex()
            .flex_col()
            .gap(space(8.0))
            .rounded(theme.popup_radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popup)
            .shadow_lg()
            .text_size(font_size())
            .text_color(theme.text)
            .children(has_swatches.then_some(swatches))
            .child(div().flex().gap(space(6.0)).child(code).child(mix))
            .children(self.is_mixing.then(|| self.mixer.clone()))
            .children(has_acts.then(|| div().flex().gap(space(6.0)).children(buttons)))
    }
}
