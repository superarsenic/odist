use super::view::{EditorView, color};
use crate::theme::Theme;
use gpui::{App, Context, Hsla, Task};
use odist_core::Selection;
use odist_scene::{Fill, Frame, Layer, Rectangle};
use std::time::Duration;

const SHOWN_FOR: Duration = Duration::from_millis(200);
const OPACITY: f32 = 0.35;

impl EditorView {
    pub fn show_copied(&mut self, copied: Selection, cx: &mut Context<Self>) {
        self.page.copied = Some(copied);
        self.hiding_copied = Some(Self::hide_copied_later(cx));
        cx.notify();
    }

    fn hide_copied_later(cx: &Context<Self>) -> Task<()> {
        cx.spawn(async move |view, cx| {
            cx.background_executor().timer(SHOWN_FOR).await;
            let _ = view.update(cx, |view, cx| {
                view.page.copied = None;
                cx.notify();
            });
        })
    }

    pub fn copied(&self) -> Option<Selection> {
        self.page.copied
    }

    pub(super) fn mark_copied(&self, frame: &mut Frame, cx: &App) {
        let Some(copied) = self.page.copied else {
            return;
        };
        let accent: Hsla = Theme::of(cx).accent;
        self.mark(frame, copied, accent.opacity(OPACITY));
    }

    pub(super) fn mark(&self, frame: &mut Frame, selection: Selection, tint: Hsla) {
        let areas = self.page.layout().selection_rectangles(selection);
        self.tint(frame, areas, tint);
    }

    pub(super) fn tint(&self, frame: &mut Frame, areas: Vec<Rectangle>, tint: Hsla) {
        let origin = self.origin();
        let fills = areas.into_iter().map(|area| Fill {
            area: Rectangle::new(
                area.x + origin.x,
                area.y + origin.y,
                area.width,
                area.height,
            ),
            color: color(tint),
        });
        frame.layer_mut(Layer::Highlights).fills.extend(fills);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::{Aids, Page};
    use gpui::{Bounds, Point, TestAppContext, VisualTestContext, px, size};
    use odist_core::{Document, DocumentParts, Id, Node, Position, Text, edit};
    use odist_text::Typesetter;

    #[gpui::test]
    fn copied_words_are_tinted_below_the_letters_until_the_text_changes(cx: &mut TestAppContext) {
        cx.update(crate::start::prepare).unwrap();
        cx.update(|cx| cx.set_global(Aids::default()));
        let nodes = vec![Node::paragraph(Text::plain("one two three"))];
        let document = Document::from_parts(DocumentParts::in_order(Id::generate(), nodes));
        let document = document.unwrap();
        let node = document.first_block().unwrap().id;
        let copied = Selection {
            anchor: Position::new(node, 0),
            caret: Position::new(node, 3),
        };
        let page = Page::new(document, Typesetter::with_bundled_fonts());
        let area = size(px(1300.0), px(700.0));
        let window = cx.open_window(area, |window, cx| EditorView::new(page, window, cx));
        let view = window.root(cx).unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.run_until_parked();
        let mut marks = |act: &dyn Fn(&mut EditorView, &mut Context<EditorView>)| {
            cx.update(|window, cx| {
                let bounds = Bounds::new(Point::default(), area);
                view.update(cx, |view, cx| {
                    act(view, cx);
                    let frame = view.frame(bounds, window, cx);
                    frame.layer(Layer::Highlights).fills.len()
                })
            })
        };
        assert_eq!(marks(&|_, _| {}), 0);
        assert_eq!(marks(&|view, cx| view.show_copied(copied, cx)), 1);
        let typing = |view: &mut EditorView, _: &mut Context<EditorView>| {
            let page = &mut view.page;
            let typed = edit::insert_text(page.document(), page.selection(), "x");
            page.commit(typed).unwrap();
        };
        assert_eq!(marks(&typing), 0);
    }
}
