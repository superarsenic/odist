use super::main_window::MainWindow;
use super::tags_tab::{TagAsked, TagsTab};
use gpui::{App, Context, Entity, Window};
use odist_workspace::Switch;

impl MainWindow {
    pub(super) fn offers_tags(&self, cx: &App) -> bool {
        self.is_shown(Switch::TagsExtension, cx) && self.view(cx).is_some()
    }

    pub(super) fn tags_follow(&self, cx: &mut Context<Self>) {
        let is_wanted = self.offers_tags(cx);
        let project = self.project().clone();
        self.tags
            .update(cx, |tags, cx| tags.follow(&project, is_wanted, cx));
    }

    pub(super) fn hear_tags(
        &mut self,
        _: &Entity<TagsTab>,
        asked: &TagAsked,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match asked {
            TagAsked::Find(name) => self.find_tag(name, window, cx),
            TagAsked::Rename { former, name } => {
                let renaming = self.project().clone().update(cx, |project, cx| {
                    project.rename_tag(former, name, window, cx)
                });
                cx.spawn(async move |main, cx| {
                    renaming.await;
                    let _ = main.update(cx, |main, cx| {
                        main.tags.update(cx, |tags, _| tags.forget());
                        main.tags_follow(cx);
                    });
                })
                .detach();
            }
        }
    }
}
