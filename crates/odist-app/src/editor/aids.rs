use super::of_window::OfWindow;
use gpui::Global;
use odist_layout::Arrangement;
use odist_workspace::{ComputerSettings, Switch};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Aids {
    pub shows_ruler: bool,
    pub shows_numbers: bool,
    pub counts_from_caret: bool,
    pub shows_bars: bool,
    pub shows_table_guides: bool,
    pub keeps_pasted_look: bool,
    pub leaves_signs: bool,
    pub keeps_line_in_middle: bool,
    pub dims_others: bool,
    pub shows_revisions: bool,
    pub offers_review: bool,
    pub offers_tags: bool,
    pub shows_comments: bool,
    pub shows_resolved_comments: bool,
    pub shows_facing_pages: bool,
    pub shows_first_page_alone: bool,
}

impl Global for Aids {}

impl OfWindow for Aids {}

impl Aids {
    pub fn chosen(settings: Option<&ComputerSettings>, is_quiet: bool) -> Self {
        let is_on = |switch| settings.is_some_and(|settings| settings.is_on(switch));
        Self {
            shows_ruler: !is_quiet && is_on(Switch::Ruler),
            shows_numbers: !is_quiet && is_on(Switch::LineNumbers),
            counts_from_caret: is_on(Switch::Vim) && is_on(Switch::RelativeLineNumbers),
            shows_bars: is_on(Switch::ParagraphBars),
            shows_table_guides: is_on(Switch::TableGuides),
            keeps_pasted_look: is_on(Switch::PasteKeepsLook),
            leaves_signs: settings
                .is_some_and(|settings| !settings.is_on(Switch::MarkdownShortcuts)),
            keeps_line_in_middle: is_quiet && is_on(Switch::TypewriterScrolling),
            offers_review: is_on(Switch::ReviewExtension),
            offers_tags: is_on(Switch::TagsExtension),
            shows_comments: !is_quiet && is_on(Switch::ReviewExtension) && is_on(Switch::Comments),
            shows_resolved_comments: is_on(Switch::ResolvedComments),
            shows_facing_pages: is_on(Switch::FacingPages),
            shows_first_page_alone: is_on(Switch::FirstPageAlone),
            shows_revisions: !is_quiet && is_on(Switch::RevisionsExtension),
            dims_others: is_quiet && is_on(Switch::DimOtherParagraphs),
        }
    }

    pub fn arrangement(self) -> Arrangement {
        if self.shows_facing_pages {
            Arrangement::Facing {
                first_is_alone: self.shows_first_page_alone,
            }
        } else {
            Arrangement::OnePerRow
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::{EditorCommand, EditorView, Page};
    use gpui::{Bounds, Point, TestAppContext, VisualTestContext, px, size};
    use odist_core::{Document, DocumentParts, Id, Node, PageSetup, Position, Selection, Text};
    use odist_scene::{Frame, Layer};
    use odist_text::Typesetter;

    const LONG: &str = "a paragraph long enough to wrap onto several display lines, because it \
                        keeps going and going well past the width of a single line of text";

    fn drawn(aids: Aids, caret_in: usize, cx: &mut TestAppContext) -> Frame {
        drawn_after(aids, caret_in, |_| (), cx)
    }

    fn drawn_after(
        aids: Aids,
        caret_in: usize,
        change: impl FnOnce(&mut Page),
        cx: &mut TestAppContext,
    ) -> Frame {
        cx.update(crate::start::prepare).unwrap();
        cx.update(|cx| cx.set_global(aids));
        let nodes = ["one", LONG, "three"].map(|text| Node::paragraph(Text::plain(text)));
        let parts = DocumentParts::in_order(Id::generate(), nodes.into());
        let document = Document::from_parts(parts).unwrap();
        let caret = Position::new(document.block_at(caret_in).unwrap().id, 0);
        let mut page =
            Page::new(document, Typesetter::with_bundled_fonts()).on_paper(&PageSetup::default());
        page.select(Selection::at(caret));
        change(&mut page);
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
        let hidden = drawn(Aids::default(), 0, cx);
        assert!(numbers(&hidden).is_empty());
        assert!(hidden.layer(Layer::ParagraphBars).fills.is_empty());

        let without_bars = Aids {
            shows_numbers: true,
            ..Aids::default()
        };
        let shown = drawn(without_bars, 0, cx);
        assert_eq!(numbers(&shown), ["1", "2", "3"]);
        assert!(shown.layer(Layer::ParagraphBars).fills.is_empty());

        let whole = Aids {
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

    #[gpui::test]
    fn guides_show_the_cells_of_a_table_without_borders(cx: &mut TestAppContext) {
        let add_table = |page: &mut Page| {
            for id in ["editor.table.insert", "editor.table.borders.none"] {
                page.run(EditorCommand::called(id).unwrap()).unwrap();
            }
        };
        let lines = |frame: &Frame| frame.layer(Layer::HiddenBorders).lines.len();
        assert_eq!(lines(&drawn_after(Aids::default(), 0, add_table, cx)), 0);
        let guided = Aids {
            shows_table_guides: true,
            ..Aids::default()
        };
        assert!(lines(&drawn_after(guided, 0, add_table, cx)) > 0);
    }
}
