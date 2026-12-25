use gpui::{App, Global};
use scribe_workspace::{ComputerSettings, Switch};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gutter {
    pub shows_numbers: bool,
    pub counts_from_caret: bool,
    pub shows_bars: bool,
}

impl Global for Gutter {}

impl Gutter {
    pub fn chosen(settings: Option<&ComputerSettings>) -> Self {
        let is_on = |switch| settings.is_some_and(|settings| settings.is_on(switch));
        Self {
            shows_numbers: is_on(Switch::LineNumbers),
            counts_from_caret: is_on(Switch::Vim) && is_on(Switch::RelativeLineNumbers),
            shows_bars: is_on(Switch::ParagraphBars),
        }
    }

    pub fn of(cx: &App) -> Self {
        cx.try_global::<Self>().copied().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::{EditorView, Page};
    use gpui::{Bounds, Point, TestAppContext, VisualTestContext, px, size};
    use scribe_core::{Document, DocumentParts, Id, Node, PageSetup, Position, Selection, Text};
    use scribe_scene::{Frame, Layer};
    use scribe_text::Typesetter;

    const LONG: &str = "a paragraph long enough to wrap onto several display lines, because it \
                        keeps going and going well past the width of a single line of text";

    fn drawn(gutter: Gutter, caret_in: usize, cx: &mut TestAppContext) -> Frame {
        cx.update(crate::start::prepare).unwrap();
        cx.update(|cx| cx.set_global(gutter));
        let nodes = ["one", LONG, "three"].map(|text| Node::paragraph(Text::plain(text)));
        let parts = DocumentParts::in_order(Id::generate(), nodes.into());
        let document = Document::from_parts(parts).unwrap();
        let caret = Position::new(document.block_at(caret_in).unwrap().id, 0);
        let mut page =
            Page::new(document, Typesetter::with_bundled_fonts()).on_paper(&PageSetup::default());
        page.select(Selection::at(caret));
        let area = size(px(1100.0), px(700.0));
        let window = cx.open_window(area, |window, cx| EditorView::new(page, window, cx));
        let view = window.root(cx).unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.run_until_parked();
        cx.update(|window, cx| {
            let bounds = Bounds::new(Point::default(), area);
            view.update(cx, |view, cx| view.frame(bounds, window, cx))
        })
    }

    fn numbers(frame: &Frame) -> Vec<&str> {
        let runs = &frame.layer(Layer::LineNumbers).glyphs;
        runs.iter().map(|run| run.text.as_ref()).collect()
    }

    #[gpui::test]
    fn the_view_draws_the_numbers_and_bars_that_are_turned_on(cx: &mut TestAppContext) {
        let hidden = drawn(Gutter::default(), 0, cx);
        assert!(numbers(&hidden).is_empty());
        assert!(hidden.layer(Layer::ParagraphBars).fills.is_empty());

        let without_bars = Gutter {
            shows_numbers: true,
            ..Gutter::default()
        };
        let shown = drawn(without_bars, 0, cx);
        assert_eq!(numbers(&shown), ["1", "2", "3"]);
        assert!(shown.layer(Layer::ParagraphBars).fills.is_empty());

        let whole = Gutter {
            shows_bars: true,
            counts_from_caret: true,
            ..without_bars
        };
        let from_caret = drawn(whole, 1, cx);
        let numbers = numbers(&from_caret);
        assert_eq!(numbers[..3], ["1", "2", "1"]);
        assert!(numbers.len() > 3);
        assert_eq!(from_caret.layer(Layer::ParagraphBars).fills.len(), 3);
    }
}
