use super::button::button;
use super::commands::WindowCommand;
use super::dialogs::{Dismiss, frame};
use super::main_window::MainWindow;
use crate::theme::{px, space};
use gpui::accesskit::Live;
use gpui::{
    App, Context, FocusHandle, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement, Styled, Window, div,
};
use odist_core::Id;
use odist_workspace::Switch;
use std::collections::HashSet;

const WIDTH: f32 = 390.0;
const AROUND: f32 = 12.0;
const HAS_COMMENTS: &str = "This chapter has comments.";
const TURN_ON: &str = "Turn on Review";
const NOT_NOW: &str = "Not now";

pub(super) struct ReviewOffer {
    considered: HashSet<Id>,
    offered: Option<Id>,
    buttons: [FocusHandle; 2],
}

impl ReviewOffer {
    pub(super) fn new(cx: &mut App) -> Self {
        Self {
            considered: HashSet::new(),
            offered: None,
            buttons: [cx.focus_handle(), cx.focus_handle()],
        }
    }
}

impl MainWindow {
    pub(super) fn consider_review(&mut self, cx: &App) {
        let has_settings = self.project().read(cx).settings().is_some();
        let Some(view) = self.view(cx).filter(|_| has_settings) else {
            return;
        };
        let page = view.read(cx).page();
        let chapter = page.document().id();
        if self.review_offer.considered.insert(chapter) {
            let comments = page.comments();
            let has_open = comments.iter().any(|comment| !comment.is_resolved);
            let is_missed = has_open && !self.offers_review(cx);
            self.review_offer.offered = is_missed.then_some(chapter);
        }
    }

    pub(super) fn review_offer(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let offered = self.review_offer.offered?;
        let view = self.view(cx)?;
        let is_here = view.read(cx).page().document().id() == offered;
        if !is_here || self.offers_review(cx) || self.is_quiet() || self.is_start_shown(cx) {
            return None;
        }
        let [first, second] = &self.review_offer.buttons;
        let accept = button("turn-on-review", TURN_ON, first, cx).on_click(cx.listener(
            |main, _, window, cx| {
                main.close_review_offer(window, cx);
                main.run_in_window(WindowCommand::Turn(Switch::ReviewExtension), window, cx);
            },
        ));
        let decline = button("leave-review-off", NOT_NOW, second, cx)
            .on_click(cx.listener(|main, _, window, cx| main.close_review_offer(window, cx)));
        let offer = frame(WIDTH, cx)
            .p(px(AROUND))
            .occlude()
            .role(Role::Status)
            .aria_label(HAS_COMMENTS)
            .a11y_synthetic_children(|tree| tree.parent_node().set_live(Live::Polite))
            .debug_selector(|| "review-offer".into())
            .on_action(
                cx.listener(|main, _: &Dismiss, window, cx| main.close_review_offer(window, cx)),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_end()
                    .gap(space(8.0))
                    .child(div().flex_1().min_w(px(120.0)).child(HAS_COMMENTS))
                    .child(div().flex().gap(space(8.0)).child(accept).child(decline)),
            );
        Some(offer)
    }

    fn close_review_offer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.review_offer.offered = None;
        self.settle_focus(window, cx);
    }
}
