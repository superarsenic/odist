use super::sight::Covered;
use super::view::EditorView;
use crate::theme::px;
use crate::theme::{Theme, small_font_size};
use gpui::{
    AnyElement, Bounds, Context, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    MouseButton, ParentElement, Pixels, Point, Role, Size, StatefulInteractiveElement, Styled,
    Window, div, point, size,
};
use gpui_component::tooltip::Tooltip;
use odist_interchange::PasteLook;

const GAP: f32 = 8.0;
const HEIGHT: f32 = 34.0;
const EDGE: f32 = 3.0;
const BETWEEN: f32 = 2.0;
const HOW_TO_REACH: &str = "press Ctrl, then the arrow keys";

struct Choice {
    look: PasteLook,
    label: &'static str,
    tip: &'static str,
    width: f32,
}

const CHOICES: [Choice; 3] = [
    Choice {
        look: PasteLook::Mine,
        label: "My styles",
        tip: "Use the fonts and sizes of your styles",
        width: 72.0,
    },
    Choice {
        look: PasteLook::Original,
        label: "Original look",
        tip: "Keep the fonts and sizes the text came with",
        width: 92.0,
    },
    Choice {
        look: PasteLook::Plain,
        label: "Text only",
        tip: "Remove all formatting",
        width: 72.0,
    },
];

fn width() -> f32 {
    let choices: f32 = CHOICES.iter().map(|choice| choice.width).sum();
    choices + BETWEEN * (CHOICES.len() - 1) as f32 + 2.0 * (EDGE + 1.0)
}

fn stepped(look: PasteLook, step: usize) -> PasteLook {
    let current = CHOICES.iter().position(|choice| choice.look == look);
    CHOICES[(current.unwrap_or(0) + step) % CHOICES.len()].look
}

pub struct PasteBar {
    corner: Point<Pixels>,
    look: PasteLook,
    theme: Theme,
}

fn own_size() -> Size<Pixels> {
    size(px(width()), px(HEIGHT))
}

pub(super) fn corner_beside(
    caret: Bounds<Pixels>,
    own: Size<Pixels>,
    view: Bounds<Pixels>,
    covered: Covered,
    is_focused: bool,
) -> Option<Point<Pixels>> {
    let is_caret_shown = caret.bottom() > view.top() && caret.top() < view.bottom();
    if !is_caret_shown && !is_focused {
        return None;
    }
    let gap = px(GAP);
    let left = gpui::px(covered.left) + gap;
    let right = view.size.width - gpui::px(covered.right) - own.width - gap;
    let lowest = view.size.height - own.height - gap;
    let below = caret.bottom() - view.top() + gap;
    let above = (caret.top() - view.top()).min(view.size.height) - own.height - gap;
    let top = if below <= lowest { below } else { above };
    let across = (caret.left() - view.left()).min(right).max(left);
    Some(point(across, top.max(gap)))
}

impl PasteBar {
    pub(super) fn beside(
        caret: Bounds<Pixels>,
        view: Bounds<Pixels>,
        covered: Covered,
        look: PasteLook,
        is_focused: bool,
        cx: &Context<EditorView>,
    ) -> Option<Self> {
        Some(Self {
            corner: corner_beside(caret, own_size(), view, covered, is_focused)?,
            look,
            theme: Theme::of(cx),
        })
    }

    pub(super) fn element(&self, focus: &FocusHandle, cx: &mut Context<EditorView>) -> AnyElement {
        let theme = &self.theme;
        let mut buttons = Vec::new();
        for choice in &CHOICES {
            buttons.push(self.button(choice, cx));
        }
        div()
            .id("paste-bar")
            .debug_selector(|| "paste-bar".into())
            .role(Role::RadioGroup)
            .aria_label("Paste options")
            .track_focus(focus)
            .absolute()
            .left(self.corner.x)
            .top(self.corner.y)
            .w(px(width()))
            .h(px(HEIGHT))
            .p(px(EDGE))
            .flex()
            .items_center()
            .gap(px(BETWEEN))
            .occlude()
            .cursor_default()
            .rounded(theme.radius)
            .bg(theme.surface)
            .text_color(theme.text)
            .text_size(small_font_size())
            .border_1()
            .border_color(theme.border)
            .focus(|style| style.border_color(theme.accent))
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_key_down(cx.listener(EditorView::press_in_paste_bar))
            .children(buttons)
            .into_any_element()
    }

    fn button(&self, choice: &'static Choice, cx: &mut Context<EditorView>) -> AnyElement {
        let theme = &self.theme;
        let is_chosen = choice.look == self.look;
        let tip = format!("{}  ({HOW_TO_REACH})", choice.tip);
        let button = div()
            .id(choice.label)
            .debug_selector(|| format!("paste-{}", choice.label))
            .role(Role::RadioButton)
            .aria_label(choice.label)
            .aria_selected(is_chosen)
            .w(px(choice.width))
            .h(px(26.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme.radius)
            .hover(|style| style.bg(theme.hover))
            .child(choice.label)
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_click(cx.listener(move |view, _, window, cx| {
                view.choose_paste_look(choice.look, window, cx);
            }));
        if is_chosen {
            button.bg(theme.pressed).into_any_element()
        } else {
            button.into_any_element()
        }
    }
}

impl EditorView {
    fn press_in_paste_bar(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        let Some(look) = self.paste_look() else {
            return;
        };
        let modifiers = event.keystroke.modifiers;
        if modifiers.control || modifiers.alt || modifiers.platform {
            return;
        }
        let back = CHOICES.len() - 1;
        match event.keystroke.key.as_str() {
            "tab" if modifiers.shift => self.choose_paste_look(stepped(look, back), window, cx),
            "left" => self.choose_paste_look(stepped(look, back), window, cx),
            "right" | "tab" => self.choose_paste_look(stepped(look, 1), window, cx),
            "escape" | "enter" | "space" => {
                self.close_paste_looks(window, cx);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::px;

    const VIEW: Bounds<Pixels> = Bounds {
        origin: Point {
            x: px(100.0),
            y: px(50.0),
        },
        size: Size {
            width: px(800.0),
            height: px(600.0),
        },
    };

    fn caret(x: f32, y: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(1.0), px(20.0)))
    }

    #[test]
    fn the_bar_stands_below_the_caret_and_above_it_at_the_end_of_the_view() {
        let nothing = Covered::default();
        let at = |x, y| corner_beside(caret(x, y), own_size(), VIEW, nothing, false);
        assert_eq!(at(300.0, 150.0), Some(point(px(200.0), px(128.0))));
        assert_eq!(at(300.0, 620.0), Some(point(px(200.0), px(528.0))));
        assert_eq!(at(300.0, 700.0), None);
        assert!(corner_beside(caret(300.0, 700.0), own_size(), VIEW, nothing, true).is_some());
    }

    #[test]
    fn the_bar_stays_beside_open_panels() {
        let covered = Covered {
            left: 200.0,
            right: 300.0,
        };
        let at = |x| {
            corner_beside(caret(x, 150.0), own_size(), VIEW, covered, false)
                .unwrap()
                .x
        };
        assert_eq!(at(120.0), px(208.0));
        assert_eq!(at(880.0), px(800.0 - 300.0 - width() - GAP));
    }

    #[test]
    fn steps_go_round_through_all_looks() {
        let looks = CHOICES.map(|choice| choice.look);
        for (index, look) in looks.into_iter().enumerate() {
            assert_eq!(stepped(look, 1), looks[(index + 1) % looks.len()]);
            assert_eq!(stepped(stepped(look, 1), looks.len() - 1), look);
        }
    }
}
