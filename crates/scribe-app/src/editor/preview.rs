use super::page::Page;
use super::view::palette;
use crate::theme::Theme;
use gpui::{
    Bounds, Context, InteractiveElement, IntoElement, ParentElement, Pixels, Render, Role,
    StatefulInteractiveElement, Styled, Window, canvas, div,
};
use scribe_core::style::{ParagraphLook, StyleSheet, Styles};
use scribe_core::{Document, DocumentParts, Id, Node, StyleRef, Text};
use scribe_layout::{FrameRequest, Overlays};
use scribe_render::FramePainter;
use scribe_scene::{Frame, Point};
use scribe_text::{Fonts, Typesetter};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

const SIDE: f32 = 20.0;
const LEAST_TOP: f32 = 12.0;

pub struct StylePreview {
    fonts: Fonts,
    page: Option<Page>,
    look: ParagraphLook,
    has_pages: bool,
    painter: Rc<RefCell<FramePainter>>,
}

impl StylePreview {
    pub fn new(fonts: Fonts) -> Self {
        Self {
            fonts,
            page: None,
            look: ParagraphLook::default(),
            has_pages: true,
            painter: Rc::default(),
        }
    }

    fn sample(&self) -> String {
        let page = self.page.as_ref();
        page.map(|page| page.document().plain_text())
            .unwrap_or_default()
    }

    pub fn show(
        &mut self,
        sample: &str,
        look: &ParagraphLook,
        has_pages: bool,
        cx: &mut Context<Self>,
    ) {
        self.has_pages = has_pages;
        let look = ParagraphLook {
            starts_page: false,
            columns: 0,
            ..look.clone()
        };
        let is_other_text = self.page.is_none() || self.sample() != sample;
        if !is_other_text && look == self.look {
            return;
        }
        if is_other_text {
            let paragraph = Node::paragraph(Text::plain(sample));
            let parts = DocumentParts::in_order(Id::generate(), vec![paragraph]);
            let document = Document::from_parts(parts).ok();
            self.page = document.map(|document| {
                let mut page = Page::new(document, Typesetter::new(self.fonts.clone()));
                page.layout_mut().work_in_steps_of(None);
                page
            });
        }
        if let Some(page) = &mut self.page {
            let mut styles = Styles::default();
            styles.paragraphs.set_look(StyleRef::Body, &look);
            page.set_styles(Arc::clone(StyleSheet::new(styles).resolved()));
        }
        self.look = look;
        cx.notify();
    }

    fn frame(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<Frame> {
        let page = self.page.as_mut()?;
        let (width, height) = (bounds.size.width.as_f32(), bounds.size.height.as_f32());
        page.fit(f32::max(width - 2.0 * SIDE, 1.0), height);
        let content = page.layout().content_height() as f32;
        let origin = Point {
            x: SIDE,
            y: ((height - content) / 2.0).max(LEAST_TOP),
        };
        Some(page.layout().frame(&FrameRequest {
            origin,
            scale: window.scale_factor(),
            palette: &palette(&Theme::of(cx), self.has_pages),
            overlays: Overlays {
                selection: None,
                whole_cells: false,
                caret: None,
                matches: None,
                table_guides: false,
            },
        }))
    }
}

impl Render for StylePreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let preview = cx.entity();
        let painter = self.painter.clone();
        let sample = self.sample();
        let selector = format!("preview-{}: {sample}", self.look.font_family);
        div()
            .id("style-preview")
            .debug_selector(move || selector)
            .role(Role::Image)
            .aria_label(format!("Preview: {sample}"))
            .size_full()
            .overflow_hidden()
            .bg(Theme::of(cx).page_colors(self.has_pages).paper)
            .child(
                canvas(
                    move |bounds, window, cx| {
                        preview.update(cx, |preview, cx| preview.frame(bounds, window, cx))
                    },
                    move |bounds, frame, window, _| {
                        let Some(frame) = frame else {
                            return;
                        };
                        let result = painter.borrow_mut().paint(&frame, bounds.origin, window);
                        if let Err(error) = result {
                            eprintln!("The preview could not be drawn: {error}");
                        }
                    },
                )
                .size_full(),
            )
    }
}
