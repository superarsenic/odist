use super::page::Page;
use super::view::palette;
use crate::theme::Theme;
use gpui::{
    Bounds, Context, InteractiveElement, IntoElement, ParentElement, Pixels, Render, Role,
    StatefulInteractiveElement, Styled, Window, canvas, div,
};
use odist_core::edit;
use odist_core::style::{
    BlockType, BoxStyleRef, BoxStyles, CharacterStyles, ParagraphLook, StyleSheet, Styles,
};
use odist_core::{
    CharacterStyleRef, Document, DocumentParts, Id, MarkRun, Marks, Node, NodeKind, StyleRef, Text,
    attribute,
};
use odist_layout::{FrameRequest, Overlays};
use odist_render::FramePainter;
use odist_scene::{Frame, Point};
use odist_text::{Fonts, Typesetter};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

const SIDE: f32 = 20.0;
const LEAST_TOP: f32 = 12.0;
const LEAST_ZOOM: f32 = 0.5;

pub struct Sample<'a> {
    pub text: &'a str,
    pub look: &'a ParagraphLook,
    pub boxed: Option<(BoxStyleRef, BoxStyles)>,
    pub words: Option<StyledWords>,
}

#[derive(Clone, PartialEq)]
pub struct StyledWords {
    pub before: usize,
    pub count: usize,
    pub style: CharacterStyleRef,
    pub styles: CharacterStyles,
}

impl StyledWords {
    fn within(&self, text: &str) -> Text {
        let end = self.before + self.count;
        let marks = Marks {
            style: Some(self.style),
            ..Marks::default()
        };
        let parts = [
            (self.before, Marks::default()),
            (self.count, marks),
            (text.chars().count().saturating_sub(end), Marks::default()),
        ];
        let runs = parts.into_iter().filter(|(length, _)| *length > 0);
        let runs = runs.map(|(length, marks)| MarkRun {
            length: length as u32,
            marks,
        });
        Text::from_runs(text, runs.collect()).unwrap_or_else(|| Text::plain(text))
    }
}

fn zoom_that_shows(content: f32, height: f32) -> f32 {
    let room = height - 2.0 * LEAST_TOP;
    (room / content.max(1.0)).clamp(LEAST_ZOOM, 1.0)
}

pub struct StylePreview {
    fonts: Fonts,
    page: Option<Page>,
    look: ParagraphLook,
    boxed: Option<(BoxStyleRef, BoxStyles)>,
    words: Option<StyledWords>,
    has_pages: bool,
    shrinks_to_fit: bool,
    painter: Rc<RefCell<FramePainter>>,
}

impl StylePreview {
    pub fn new(fonts: Fonts) -> Self {
        Self {
            fonts,
            page: None,
            look: ParagraphLook::default(),
            boxed: None,
            words: None,
            has_pages: true,
            shrinks_to_fit: false,
            painter: Rc::default(),
        }
    }

    fn sample(&self) -> String {
        let page = self.page.as_ref();
        page.map(|page| page.document().plain_text())
            .unwrap_or_default()
    }

    fn described(&self) -> (Arc<str>, String) {
        let words = self.words.as_ref();
        let of_words = words.and_then(|words| words.styles.look(words.style)?.font);
        let usual = of_words.unwrap_or_else(|| Arc::clone(&self.look.font_family));
        let boxed = self.boxed.as_ref();
        let look = boxed.and_then(|(style, boxes)| Some((boxes.look(*style)?, *style, boxes)));
        let Some((look, style, boxes)) = look else {
            return (usual, self.sample());
        };
        let label = look.label.map(|label| label.to_string());
        let label = label.or_else(|| boxes.name(style));
        let label = label.filter(|_| look.labelled);
        let text = label.into_iter().chain([self.sample()]);
        let text: Vec<_> = text.collect();
        (look.font.unwrap_or(usual), text.join(": "))
    }

    pub fn show(
        &mut self,
        Sample {
            text,
            look,
            boxed,
            words,
        }: Sample<'_>,
        has_pages: bool,
        cx: &mut Context<Self>,
    ) {
        self.has_pages = has_pages;
        let look = ParagraphLook {
            starts_page: false,
            columns: 0,
            ..look.clone()
        };
        let box_of = |boxed: &Option<(BoxStyleRef, BoxStyles)>| boxed.as_ref().map(|boxed| boxed.0);
        let is_other_box = box_of(&self.boxed) != box_of(&boxed);
        let key_of = |words: &Option<StyledWords>| words.as_ref().map(|words| words.style);
        let are_other_words = key_of(&self.words) != key_of(&words);
        let is_other_text =
            is_other_box || are_other_words || self.page.is_none() || self.sample() != text;
        if !is_other_text && look == self.look && boxed == self.boxed && words == self.words {
            return;
        }
        if is_other_text {
            let text = words
                .as_ref()
                .map_or_else(|| Text::plain(text), |words| words.within(text));
            let mut nodes = vec![Node::paragraph(text)];
            if let Some(style) = box_of(&boxed) {
                let mut callout = Node::container(NodeKind::Callout);
                let kind = Some(style.name().as_ref().into());
                callout.attributes = callout.attributes.with(attribute::CALLOUT_KIND, kind);
                nodes[0].parent = Some(callout.id);
                nodes.push(callout);
            }
            let parts = DocumentParts::in_order(Id::generate(), nodes);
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
            if let Some((_, boxes)) = &boxed {
                styles.boxes = boxes.clone();
            }
            if let Some(words) = &words {
                styles.characters = words.styles.clone();
            }
            page.set_styles(Arc::clone(StyleSheet::new(styles).resolved()));
        }
        self.look = look;
        self.boxed = boxed;
        self.words = words;
        cx.notify();
    }

    pub fn show_block(
        &mut self,
        block: Option<&BlockType>,
        styles: Styles,
        has_pages: bool,
        cx: &mut Context<Self>,
    ) {
        self.has_pages = has_pages;
        let document = block.and_then(edit::sample_of_block);
        self.shrinks_to_fit = true;
        self.page = document.map(|document| {
            let mut page = Page::new(document, Typesetter::new(self.fonts.clone()));
            page.layout_mut().work_in_steps_of(None);
            page.set_styles(Arc::clone(StyleSheet::new(styles).resolved()));
            page
        });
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
        let mut content = page.layout().content_height() as f32;
        let mut zoom = 1.0;
        if self.shrinks_to_fit {
            zoom = zoom_that_shows(content, height);
            page.fit(f32::max((width - 2.0 * SIDE) / zoom, 1.0), height / zoom);
            content = page.layout().content_height() as f32;
        }
        let origin = Point {
            x: SIDE / zoom,
            y: ((height / zoom - content) / 2.0).max(LEAST_TOP / zoom),
        };
        Some(page.layout().frame(&FrameRequest {
            origin,
            scale: window.scale_factor() * zoom,
            palette: &palette(&Theme::of(cx), self.has_pages),
            overlays: Overlays {
                selection: None,
                whole_cells: false,
                caret: None,
                matches: None,
                unknown_words: None,
                table_guides: false,
                in_full_color: None,
            },
        }))
    }
}

impl Render for StylePreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let preview = cx.entity();
        let painter = self.painter.clone();
        let (font, sample) = self.described();
        let selector = format!("preview-{font}: {sample}");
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

#[cfg(test)]
mod tests {
    use super::zoom_that_shows;

    #[test]
    fn a_tall_block_is_shrunk_to_half_its_size_at_most() {
        assert_eq!(zoom_that_shows(100.0, 324.0), 1.0);
        assert_eq!(zoom_that_shows(400.0, 324.0), 0.75);
        assert_eq!(zoom_that_shows(4000.0, 324.0), 0.5);
    }
}
