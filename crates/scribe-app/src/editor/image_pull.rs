use super::images::resized;
use super::{EditorView, Notice};
use gpui::{Context, CursorStyle, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Window};
use scribe_layout::{GrabbedPicture, PictureHandle};

pub struct ImagePull {
    grabbed: GrabbedPicture,
    handle: PictureHandle,
    pressed: gpui::Point<Pixels>,
    pulled_to: Option<f32>,
}

pub const fn cursor_over_handle(handle: PictureHandle) -> CursorStyle {
    if handle.is_at_the_top == handle.is_on_the_right {
        CursorStyle::ResizeUpRightDownLeft
    } else {
        CursorStyle::ResizeUpLeftDownRight
    }
}

impl EditorView {
    pub fn handle_at_hand(&self) -> Option<PictureHandle> {
        let pulled = self.image_pull.as_ref().map(|pull| pull.handle);
        pulled.or(self.handle_below_mouse)
    }

    fn handle_at(&mut self, position: gpui::Point<Pixels>) -> Option<PictureHandle> {
        let place = self.on_page(position);
        let selection = self.page.selection();
        self.page.layout_mut().picture_handle_at(selection, place)
    }

    pub(super) fn grab_image(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if event.button != MouseButton::Left || self.handle_at(event.position).is_none() {
            return false;
        }
        self.accept_composition(window, cx);
        let Some(handle) = self.handle_at(event.position) else {
            return false;
        };
        let place = self.on_page(event.position);
        let selection = self.page.selection();
        let grabbed = self.page.layout_mut().grab_picture(selection, place);
        self.image_pull = grabbed.map(|grabbed| ImagePull {
            grabbed,
            handle,
            pressed: event.position,
            pulled_to: None,
        });
        cx.notify();
        self.image_pull.is_some()
    }

    pub(super) fn pull_image(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            self.drop_image(cx);
            return;
        }
        let place = self.on_page(event.position);
        let Some(pull) = &mut self.image_pull else {
            return;
        };
        if event.position.x == pull.pressed.x && pull.pulled_to.is_none() {
            return;
        }
        let percent = pull.grabbed.percent_at(place);
        let position = pull.grabbed.position;
        pull.pulled_to = Some(percent);
        let shown = self
            .page
            .preview(|document, selection| resized(document, selection, position, percent));
        if let Err(refusal) = shown {
            cx.emit(Notice::from(&refusal));
        }
        cx.notify();
    }

    pub(super) fn let_go_of_image(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pull) = self.image_pull.take() else {
            return;
        };
        cx.notify();
        self.page.end_preview();
        if let Some(percent) = pull.pulled_to {
            self.change(window, cx, |page| {
                let place = pull.grabbed.position;
                let edit = resized(page.document(), page.selection(), place, percent);
                page.commit_in_place(edit)
            });
        }
    }

    pub(super) fn drop_image(&mut self, cx: &mut Context<Self>) {
        if self.image_pull.take().is_some() {
            self.page.end_preview();
            cx.notify();
        }
    }

    pub(super) fn see_handle_below(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let is_free = event.pressed_button.is_none() && self.is_over_text(event.position);
        let handle = is_free.then(|| self.handle_at(event.position)).flatten();
        if handle != self.handle_below_mouse {
            self.handle_below_mouse = handle;
            cx.notify();
        }
    }
}
