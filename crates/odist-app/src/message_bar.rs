use crate::theme::Theme;
use gpui::accesskit::Live;
use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Task, Window, div, px,
};
use std::time::Duration;

const SHOWN_FOR: Duration = Duration::from_secs(10);

#[derive(Default)]
pub struct MessageBar {
    text: Option<SharedString>,
    hiding: Option<Task<()>>,
}

impl MessageBar {
    pub fn show(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.text = Some(text.into());
        self.hiding = Some(cx.spawn(async move |bar, cx| {
            cx.background_executor().timer(SHOWN_FOR).await;
            let _ = bar.update(cx, |bar, cx| {
                bar.text = None;
                cx.notify();
            });
        }));
        cx.notify();
    }
}

impl Render for MessageBar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let place = div()
            .id("message")
            .role(Role::Status)
            .a11y_synthetic_children(|tree| tree.parent_node().set_live(Live::Polite));
        match &self.text {
            Some(text) => place
                .debug_selector(|| format!("message-{text}"))
                .aria_label(text.clone())
                .px(px(12.0))
                .py(px(8.0))
                .rounded(theme.radius)
                .border_1()
                .border_color(theme.border)
                .bg(theme.surface)
                .text_color(theme.text)
                .child(text.clone()),
            None => place,
        }
    }
}
