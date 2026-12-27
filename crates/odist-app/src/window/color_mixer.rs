use super::color_chooser::{color_of_code, is_part_of_code};
use crate::theme::Theme;
use crate::theme::{px, space};
use gpui::{
    AnyElement, AppContext, Bounds, Context, DispatchPhase, Entity, EventEmitter, FocusHandle,
    Hsla, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point, Render, Role,
    StatefulInteractiveElement, Styled, Subscription, Window, black, canvas, div,
    linear_color_stop, linear_gradient, rgb, white,
};
use gpui_base::A11yDisabledExt;
use gpui_component::input::{InputEvent, InputState};
use odist_core::ColorChoice;
use std::cell::Cell;
use std::rc::Rc;

pub(super) const WIDTH: f32 = 260.0;
const FIELD: f32 = 120.0;
const STRIP: f32 = 16.0;
const KNOB: f32 = 12.0;
const STEP: f32 = 0.02;
const LARGE_STEP: f32 = 0.1;
const SECTORS: u8 = 6;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Mix {
    hue: f32,
    saturation: f32,
    brightness: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Field,
    Hue,
}

const USUAL: u32 = 0x0024_62d7;

pub enum MixerEvent {
    Changed,
    Entered(u32),
}

pub struct ColorMixer {
    mix: Mix,
    code: Entity<InputState>,
    field: FocusHandle,
    hue: FocusHandle,
    places: [Rc<Cell<Bounds<Pixels>>>; 2],
    pulled: Option<Part>,
    _typing: Subscription,
}

impl EventEmitter<MixerEvent> for ColorMixer {}

impl Mix {
    fn of(color: u32) -> Self {
        let [_, red, green, blue] = color.to_be_bytes().map(|part| f32::from(part) / 255.0);
        let most = red.max(green).max(blue);
        let range = most - red.min(green).min(blue);
        let sector = if range <= 0.0 {
            0.0
        } else if most <= red {
            ((green - blue) / range).rem_euclid(6.0)
        } else if most <= green {
            (blue - red) / range + 2.0
        } else {
            (red - green) / range + 4.0
        };
        Self {
            hue: sector / 6.0,
            saturation: if most <= 0.0 { 0.0 } else { range / most },
            brightness: most,
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a share between 0 and 1 becomes a byte"
    )]
    fn color(self) -> u32 {
        let part = |from: f32| {
            let along = (from + self.hue * 6.0).rem_euclid(6.0);
            let less = along.min(4.0 - along).clamp(0.0, 1.0);
            let share = self.brightness * (1.0 - self.saturation * less);
            (share * 255.0).round() as u8
        };
        u32::from_be_bytes([0, part(5.0), part(3.0), part(1.0)])
    }

    fn moved(mut self, part: Part, along: f32, down: f32) -> Self {
        match part {
            Part::Field => {
                self.saturation = along.clamp(0.0, 1.0);
                self.brightness = (1.0 - down).clamp(0.0, 1.0);
            }
            Part::Hue => self.hue = along.clamp(0.0, 1.0),
        }
        self
    }

    fn stepped(self, part: Part, key: &str, step: f32) -> Option<Self> {
        let (along, down) = match key {
            "right" => (step, 0.0),
            "left" => (-step, 0.0),
            "down" => (0.0, step),
            "up" => (0.0, -step),
            _ => return None,
        };
        Some(match part {
            Part::Field => self.moved(part, self.saturation + along, 1.0 - self.brightness + down),
            Part::Hue => self.moved(part, self.hue + along - down, 0.0),
        })
    }
}

fn pure(hue: f32) -> Hsla {
    let mix = Mix {
        hue,
        saturation: 1.0,
        brightness: 1.0,
    };
    rgb(mix.color()).into()
}

pub(super) fn text_of(color: u32) -> String {
    format!("#{color:06x}")
}

pub(super) fn number_of(choice: ColorChoice) -> Option<u32> {
    match choice {
        ColorChoice::Exact(exact) => {
            u32::from_str_radix(exact.text().trim_start_matches('#'), 16).ok()
        }
        _ => None,
    }
}

fn knob(along: f32, down: Option<f32>) -> impl IntoElement {
    let knob = div()
        .absolute()
        .left(gpui::relative(along))
        .ml(px(-KNOB / 2.0))
        .size(px(KNOB))
        .rounded_full()
        .border_2()
        .border_color(white())
        .child(
            div()
                .size_full()
                .rounded_full()
                .border_1()
                .border_color(black()),
        );
    match down {
        Some(down) => knob.top(gpui::relative(down)).mt(px(-KNOB / 2.0)),
        None => knob.top(px((STRIP - KNOB) / 2.0 - 1.0)),
    }
}

impl ColorMixer {
    pub fn new(color: Option<u32>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let code = cx.new(|cx| {
            InputState::new(window, cx)
                .validate(|text, _| is_part_of_code(text))
                .placeholder("#rrggbb")
                .default_value(color.map(text_of).unwrap_or_default())
        });
        let typing = cx.subscribe(&code, |mixer, code, event: &InputEvent, cx| {
            let typed = color_of_code(&code.read(cx).value()).and_then(number_of);
            let Some(color) = typed else {
                return;
            };
            match event {
                InputEvent::Change if color != mixer.mix.color() => {
                    mixer.mix = Mix::of(color);
                    cx.emit(MixerEvent::Changed);
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => cx.emit(MixerEvent::Entered(color)),
                _ => {}
            }
        });
        Self {
            mix: Mix::of(color.unwrap_or(USUAL)),
            code,
            field: cx.focus_handle().tab_stop(true),
            hue: cx.focus_handle().tab_stop(true),
            places: Default::default(),
            pulled: None,
            _typing: typing,
        }
    }

    pub fn color(&self) -> u32 {
        self.mix.color()
    }

    pub const fn code(&self) -> &Entity<InputState> {
        &self.code
    }

    pub fn stops(&self) -> [FocusHandle; 2] {
        [self.field.clone(), self.hue.clone()]
    }

    fn write_code(&self, window: &mut Window, cx: &mut Context<Self>) {
        let text = text_of(self.mix.color());
        self.code
            .update(cx, |code, cx| code.set_value(text, window, cx));
    }

    fn change(&mut self, mix: Mix, window: &mut Window, cx: &mut Context<Self>) {
        if mix == self.mix {
            return;
        }
        let before = self.mix.color();
        self.mix = mix;
        let color = mix.color();
        if color != before {
            self.write_code(window, cx);
            cx.emit(MixerEvent::Changed);
        }
        cx.notify();
    }

    fn pull(&mut self, part: Part, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let place = self.places[part as usize].get();
        if place.size.width <= px(0.0) || place.size.height <= px(0.0) {
            return;
        }
        let along = (at.x - place.origin.x) / place.size.width;
        let down = (at.y - place.origin.y) / place.size.height;
        self.change(self.mix.moved(part, along, down), window, cx);
    }

    const fn focus_of(&self, part: Part) -> &FocusHandle {
        match part {
            Part::Field => &self.field,
            Part::Hue => &self.hue,
        }
    }

    fn follow_mouse(&self, part: Part, cx: &Context<Self>) -> impl IntoElement + use<> {
        let place = Rc::clone(&self.places[part as usize]);
        let is_pulled = self.pulled == Some(part);
        let mixer = cx.entity();
        canvas(
            move |bounds, _, _| place.set(bounds),
            move |_, (), window, _| {
                if !is_pulled {
                    return;
                }
                let released = mixer.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture {
                        mixer.update(cx, |mixer, cx| {
                            if event.pressed_button == Some(MouseButton::Left) {
                                mixer.pull(part, event.position, window, cx);
                            } else {
                                mixer.pulled = None;
                                cx.notify();
                            }
                        });
                    }
                });
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        released.update(cx, |mixer, cx| {
                            mixer.pulled = None;
                            cx.notify();
                        });
                    }
                });
            },
        )
        .absolute()
        .size_full()
    }

    fn part(
        &self,
        part: Part,
        height: f32,
        content: Vec<AnyElement>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = Theme::of(cx);
        let (id, label, value) = match part {
            Part::Field => (
                "mixer-field",
                "Saturation and brightness",
                self.mix.saturation,
            ),
            Part::Hue => ("mixer-hue", "Hue", self.mix.hue),
        };
        div()
            .id(id)
            .debug_selector(move || id.into())
            .role(Role::Slider)
            .aria_label(label)
            .aria_value(text_of(self.mix.color()))
            .aria_numeric_value(f64::from(value * 100.0).round())
            .aria_min_numeric_value(0.0)
            .aria_max_numeric_value(100.0)
            .track_focus(self.focus_of(part))
            .w_full()
            .p(px(2.0))
            .rounded(theme.small_radius)
            .border_1()
            .border_color(theme.border)
            .focus(|style| style.border_color(theme.accent))
            .on_key_down(cx.listener(move |mixer, event: &KeyDownEvent, window, cx| {
                let step = if event.keystroke.modifiers.shift {
                    LARGE_STEP
                } else {
                    STEP
                };
                let stepped = mixer.mix.stepped(part, &event.keystroke.key, step);
                if let Some(mix) = stepped {
                    cx.stop_propagation();
                    mixer.change(mix, window, cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |mixer, event: &MouseDownEvent, window, cx| {
                    window.focus(mixer.focus_of(part), cx);
                    mixer.pulled = Some(part);
                    mixer.pull(part, event.position, window, cx);
                    cx.notify();
                }),
            )
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(height))
                    .children(content)
                    .child(self.follow_mouse(part, cx)),
            )
            .a11y_disabled(false)
            .into_any_element()
    }
}

impl Render for ColorMixer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shade = |angle, color: Hsla| {
            let fading = linear_gradient(
                angle,
                linear_color_stop(color, 0.0),
                linear_color_stop(color.opacity(0.0), 1.0),
            );
            div().absolute().size_full().bg(fading).into_any_element()
        };
        let base = div().absolute().size_full().bg(pure(self.mix.hue));
        let down = 1.0 - self.mix.brightness;
        let field_content = vec![
            base.into_any_element(),
            shade(90.0, white()),
            shade(0.0, black()),
            knob(self.mix.saturation, Some(down)).into_any_element(),
        ];
        let sectors = (0..SECTORS).map(|sector| {
            let share = |sector: u8| f32::from(sector) / f32::from(SECTORS);
            div().flex_1().h_full().bg(linear_gradient(
                90.0,
                linear_color_stop(pure(share(sector)), 0.0),
                linear_color_stop(pure(share(sector + 1)), 1.0),
            ))
        });
        let rainbow = div().absolute().size_full().flex().children(sectors);
        let hue_content = vec![
            rainbow.into_any_element(),
            knob(self.mix.hue, None).into_any_element(),
        ];
        div()
            .debug_selector(|| "color-mixer".into())
            .w(px(WIDTH))
            .flex()
            .flex_col()
            .gap(space(6.0))
            .child(self.part(Part::Field, FIELD, field_content, cx))
            .child(self.part(Part::Hue, STRIP, hue_content, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_survive_the_way_through_the_mixer() {
        for color in (0..=0x00ff_ffff).step_by(4099) {
            assert_eq!(Mix::of(color).color(), color, "{color:06x}");
        }
    }

    #[test]
    fn steps_stop_at_the_edges() {
        let white = Mix::of(0x00ff_ffff);
        assert_eq!(white.stepped(Part::Field, "up", STEP), Some(white));
        assert_eq!(white.stepped(Part::Field, "left", STEP), Some(white));
        assert_eq!(white.stepped(Part::Hue, "left", STEP), Some(white));
        assert_eq!(white.stepped(Part::Hue, "enter", STEP), None);
        let greyer = white.stepped(Part::Field, "down", LARGE_STEP).unwrap();
        assert!(greyer.brightness < 1.0);
    }
}
