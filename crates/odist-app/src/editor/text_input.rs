use super::EditorView;
use super::input_text::{character_at, units_before};
use gpui::{Bounds, Context, EntityInputHandler, Pixels, Point, UTF16Selection, Window};
use odist_core::CharOffset;
use std::ops::Range;

const TYPED_AFTER_MARKER: &str = " ";

impl EntityInputHandler for EditorView {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let input = self.page().input_text();
        let range = input.to_characters(&range);
        *adjusted_range = Some(input.to_units(&range));
        Some(input.slice(&range))
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let input = self.page().input_text();
        Some(UTF16Selection {
            range: input.to_units(&input.selected),
            reversed: input.is_reversed,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        let input = self.page().input_text();
        input.composed.as_ref().map(|range| input.to_units(range))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.type_over(None, cx) {
            self.change(window, cx, |page| page.accept_composition().map(drop));
        }
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_unwanted = !self.input_mode().takes_text() || self.was_accepted_already(text);
        if is_unwanted || self.type_over(Some(text.to_owned()), cx) {
            return;
        }
        self.change(window, cx, |page| {
            let replaced = range.map(|range| page.input_text().to_characters(&range));
            page.write(replaced, text)?;
            if text == TYPED_AFTER_MARKER {
                page.start_typed_format()?;
            }
            Ok(())
        });
        self.typed_at_caret();
        self.offer_tags(cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new_text: &str,
        new_selected_range: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.input_mode().takes_text() || self.was_accepted_already(new_text) {
            return;
        }
        let end = units_before(new_text, CharOffset(u32::MAX));
        let cursor = new_selected_range.map_or(end, |range| range.end);
        self.change(window, cx, |page| {
            let replaced = range.map(|range| page.input_text().to_characters(&range));
            page.compose(replaced, new_text, character_at(new_text, cursor))
        });
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.page().input_text().to_characters(&range);
        let start = self.page_mut().rectangle_in_input(range.start)?;
        let end = self.page_mut().rectangle_in_input(range.end)?;
        let mut area = start;
        if start.y == end.y {
            area.x = start.x.min(end.x);
            area.width = start.right().max(end.right()) - area.x;
        }
        Some(self.in_window(area))
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let point = self.on_page(point);
        let offset = self.page_mut().input_offset_at(point)?;
        Some(units_before(&self.page().input_text().text, offset))
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change(window, cx, |page| {
            page.select_input(range);
            Ok(())
        });
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        let text = self.page().input_text().text;
        Some(units_before(&text, CharOffset(u32::MAX)))
    }

    fn accepts_text_input(&self, _: &mut Window, _: &mut Context<Self>) -> bool {
        !self.is_ending_input() && self.input_mode().takes_text()
    }
}
