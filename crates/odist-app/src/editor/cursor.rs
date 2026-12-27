use crate::theme::{PageColors, visible_on};
use gpui::{App, Global, Hsla};
use odist_layout::CaretShape;
use odist_workspace::{ComputerSettings, CursorColor, CursorShape, CursorThickness, Switch};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cursor {
    pub shape: CaretShape,
    pub thickness: f32,
    pub color: CursorColor,
    pub own_color: Option<u32>,
    pub blinks: bool,
}

impl Global for Cursor {}

impl Default for Cursor {
    fn default() -> Self {
        Self {
            shape: CaretShape::Bar,
            thickness: CursorThickness::default().in_points(),
            color: CursorColor::default(),
            own_color: None,
            blinks: true,
        }
    }
}

impl Cursor {
    pub fn chosen(settings: &ComputerSettings, shape_shows_mode: bool) -> Self {
        let shape = match settings.cursor_shape() {
            _ if shape_shows_mode => CaretShape::Bar,
            CursorShape::Line => CaretShape::Bar,
            CursorShape::Block => CaretShape::Block,
            CursorShape::Underline => CaretShape::Underline,
        };
        Self {
            shape,
            thickness: settings.cursor_thickness().in_points(),
            color: settings.cursor_color(),
            own_color: settings.own_cursor_color(),
            blinks: settings.is_on(Switch::CursorBlinks),
        }
    }

    pub fn of(cx: &App) -> Self {
        cx.try_global::<Self>().copied().unwrap_or_default()
    }

    pub fn color_on(&self, page: &PageColors) -> Hsla {
        match (self.color, self.own_color) {
            (CursorColor::Text, _) => page.text,
            (CursorColor::Own, Some(color)) => visible_on(color, page.paper),
            _ => page.accent,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::{EditorView, Page};
    use gpui::{Bounds, Focusable, Point, TestAppContext, VisualTestContext, px, size};
    use odist_core::{Document, DocumentParts, Id, Node, Position, Selection, Text};
    use odist_scene::Layer;
    use odist_text::Typesetter;
    use std::time::Duration;

    fn is_drawn_over_time(cursor: Cursor, cx: &mut TestAppContext) -> Vec<bool> {
        cx.update(crate::start::prepare).unwrap();
        cx.update(|cx| cx.set_global(cursor));
        let nodes = vec![Node::paragraph(Text::plain("one"))];
        let parts = DocumentParts::in_order(Id::generate(), nodes);
        let document = Document::from_parts(parts).unwrap();
        let start = Position::new(document.block_at(0).unwrap().id, 0);
        let mut page = Page::new(document, Typesetter::with_bundled_fonts());
        page.select(Selection::at(start));
        let area = size(px(800.0), px(600.0));
        let window = cx.open_window(area, |window, cx| EditorView::new(page, window, cx));
        let view = window.root(cx).unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.update(|window, cx| {
            window.activate_window();
            window.focus(&view.focus_handle(cx), cx);
        });
        let steps = (0..6).map(|_| {
            cx.run_until_parked();
            let frame = cx.update(|window, cx| {
                let bounds = Bounds::new(Point::default(), area);
                view.update(cx, |view, cx| view.frame(bounds, window, cx))
            });
            cx.executor().advance_clock(Duration::from_millis(540));
            !frame.layer(Layer::Input).fills.is_empty()
        });
        steps.collect()
    }

    #[gpui::test]
    fn the_cursor_blinks_only_if_it_should(cx: &mut TestAppContext) {
        let blinking = is_drawn_over_time(Cursor::default(), cx);
        assert_eq!(blinking, [true, false, true, false, true, false]);
        let steady = Cursor {
            blinks: false,
            ..Cursor::default()
        };
        assert_eq!(is_drawn_over_time(steady, cx), [true; 6]);
    }
}
