use super::main_window::MainWindow;
use crate::editor::{Pointed, Target};
use crate::theme::px;
use crate::theme::{Theme, small_font_size};
use gpui::{
    Anchor, App, Bounds, Context, InteractiveElement, IntoElement, ParentElement, Pixels, Role,
    SharedString, StatefulInteractiveElement, Styled, Task, anchored, deferred, div, point,
};
use odist_commands::System;
use std::time::Duration;

const HOW_TO_OPEN: &str = match System::CURRENT {
    System::Mac => "Cmd+click to open",
    System::Other => "Ctrl+click to open",
};
const SHOWN_AFTER: Duration = Duration::from_millis(500);
const WIDEST: f32 = 420.0;
const ABOVE_TEXT: f32 = 4.0;
const FROM_THE_EDGES: f32 = 8.0;

#[derive(Clone)]
struct Shown {
    text: SharedString,
    is_link: bool,
    place: Bounds<Pixels>,
}

#[derive(Default)]
pub struct TextTip {
    shown: Option<Shown>,
    waiting: Option<Task<()>>,
}

impl MainWindow {
    pub(super) fn point_at(&mut self, pointed: Option<Pointed>, cx: &mut Context<Self>) {
        self.text_tip = TextTip::default();
        cx.notify();
        let Some(Pointed { target, place }) = pointed else {
            return;
        };
        let is_link = matches!(target, Target::Link(_));
        let describing = match target {
            Target::Link(address) => self.description_of_link(&address, cx),
            Target::FootnoteMark { text, .. } if !text.is_empty() => Task::ready(text),
            Target::FootnoteMark { .. } | Target::FootnoteNumber(_) => return,
        };
        self.text_tip.waiting = Some(cx.spawn(async move |main, cx| {
            cx.background_executor().timer(SHOWN_AFTER).await;
            let text = describing.await.into();
            let _ = main.update(cx, |main, cx| {
                main.text_tip.shown = Some(Shown {
                    text,
                    is_link,
                    place,
                });
                cx.notify();
            });
        }));
    }

    pub fn shown_text_tip(&self) -> Option<&SharedString> {
        self.text_tip.shown.as_ref().map(|shown| &shown.text)
    }

    pub(super) fn text_tip(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let Shown {
            text,
            is_link,
            place,
        } = self.text_tip.shown.clone()?;
        let theme = Theme::of(cx);
        let tip = div()
            .id("text-tip")
            .debug_selector(|| "text-tip".into())
            .role(Role::Tooltip)
            .aria_label(text.clone())
            .max_w(px(WIDEST))
            .px(px(8.0))
            .py(px(4.0))
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popup)
            .text_size(small_font_size())
            .text_color(theme.text);
        let tip = if is_link {
            tip.child(div().truncate().child(text)).child(HOW_TO_OPEN)
        } else {
            tip.child(text)
        };
        let popup = anchored()
            .anchor(Anchor::BottomLeft)
            .position(point(place.left(), place.top() - px(ABOVE_TEXT)))
            .snap_to_window_with_margin(px(FROM_THE_EDGES))
            .child(tip);
        Some(deferred(popup))
    }
}
