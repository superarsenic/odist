use super::page::Page;
use super::view::EditorView;
use gpui::{Bounds, Context, MouseButton, MouseDownEvent, Pixels, Window};
use scribe_core::{Id, Position, edit};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NamedPart {
    Box(Id),
    Picture(Position),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LabelWanted(pub NamedPart);

impl Page {
    pub fn name_of(&self, named: NamedPart) -> Option<String> {
        match named {
            NamedPart::Box(callout) => self.label_of_box(callout),
            NamedPart::Picture(place) => self.description_of(place),
        }
    }
}

impl EditorView {
    pub(super) fn press_label(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let place = self.on_page(event.position);
        let callout = self.page().layout().box_label_at(place);
        let Some(callout) = callout.filter(|_| event.button == MouseButton::Left) else {
            return false;
        };
        self.accept_composition(window, cx);
        cx.emit(LabelWanted(NamedPart::Box(callout)));
        true
    }

    pub(super) fn ask_for_label(&mut self, cx: &mut Context<Self>) {
        let page = self.page();
        let callout = edit::callout_around(page.document(), page.selection());
        self.ask_for_name(callout.map(|callout| NamedPart::Box(callout.id)), cx);
    }

    pub(super) fn ask_for_description(&mut self, cx: &mut Context<Self>) {
        let place = self.page().chosen_picture();
        self.ask_for_name(place.map(NamedPart::Picture), cx);
    }

    fn ask_for_name(&mut self, named: Option<NamedPart>, cx: &mut Context<Self>) {
        if let Some(named) = named {
            self.page_mut().show_caret();
            cx.emit(LabelWanted(named));
            cx.notify();
        }
    }

    pub fn place_to_name(&mut self, named: NamedPart) -> Option<Bounds<Pixels>> {
        let layout = self.page_mut().layout_mut();
        let area = match named {
            NamedPart::Box(callout) => layout
                .box_label_area(callout)
                .or_else(|| layout.box_areas(callout).first().copied()),
            NamedPart::Picture(place) => layout.picture_area(place),
        };
        Some(self.in_window(area?))
    }

    pub fn set_name(
        &mut self,
        named: NamedPart,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change(window, cx, |page| match named {
            NamedPart::Box(callout) => page.name_box(callout, name),
            NamedPart::Picture(place) => page.describe_picture(place, name),
        });
    }
}
