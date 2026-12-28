use super::layout_pool::LayoutPool;
use super::page::Page;
use super::pictures::Pictures;
use super::sight::{Sight, Zoom};
use crate::theme::Theme;
use gpui::{
    AppContext, Bounds, Context, InteractiveElement, IntoElement, ParentElement, Pixels, Render,
    Role, ScrollEvent, StatefulInteractiveElement, Styled, Window, canvas, div, px, white,
};
use odist_core::PageSetup;
use odist_core::style::ResolvedStyles;
use odist_interchange::Assets;
use odist_layout::{FrameRequest, Overlays, PictureState};
use odist_render::FramePainter;
use odist_scene::Frame;
use odist_text::{Fonts, Typesetter};
use odist_workspace::{ChapterContents, PRINTED_PALETTE, decoded};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

const WHEEL_LINE: Pixels = px(24.0);

pub struct PagePreview {
    fonts: Fonts,
    page: Option<Page>,
    assets: Assets,
    pictures: Pictures,
    sight: Sight,
    painter: Rc<RefCell<FramePainter>>,
}

impl PagePreview {
    pub fn new(fonts: Fonts) -> Self {
        Self {
            fonts,
            page: None,
            assets: Assets::new(),
            pictures: Pictures::default(),
            sight: Sight::with_zoom(Zoom::default()),
            painter: Rc::default(),
        }
    }

    pub fn show(
        &mut self,
        contents: ChapterContents,
        setup: &PageSetup,
        styles: &Arc<ResolvedStyles>,
        cx: &mut Context<Self>,
    ) {
        let setup = PageSetup {
            pageless: false,
            ..setup.clone()
        };
        self.show_as_set_up(contents, &setup, styles, cx);
    }

    pub fn show_without_pages(
        &mut self,
        contents: ChapterContents,
        styles: &Arc<ResolvedStyles>,
        cx: &mut Context<Self>,
    ) {
        let setup = PageSetup {
            pageless: true,
            ..PageSetup::default()
        };
        self.show_as_set_up(contents, &setup, styles, cx);
    }

    fn show_as_set_up(
        &mut self,
        contents: ChapterContents,
        setup: &PageSetup,
        styles: &Arc<ResolvedStyles>,
        cx: &mut Context<Self>,
    ) {
        let mut page = Page::new(contents.document, Typesetter::new(self.fonts.clone()));
        page.set_styles(Arc::clone(styles));
        page.set_setup(setup);
        self.page = Some(page);
        self.assets = contents.assets;
        self.pictures = Pictures::default();
        self.sight = Sight::with_zoom(Zoom::default());
        cx.notify();
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.page = None;
        self.assets = Assets::new();
        cx.notify();
    }

    pub fn page_count(&self) -> Option<u32> {
        let count = self.page.as_ref()?.layout().page_count()?;
        (!count.is_provisional).then_some(count.pages)
    }

    pub fn is_page_as_wide_as_the_view(&self) -> bool {
        let paper = self.page.as_ref().and_then(Page::paper);
        paper.is_some_and(|paper| {
            let shown = paper.width * self.sight.zoom().scale();
            let width = self.sight.width();
            shown <= width && shown > width * 0.7
        })
    }

    pub fn scroll_by(&mut self, distance: f32, cx: &mut Context<Self>) {
        if let Some(page) = &mut self.page {
            let paper = page.paper().cloned();
            self.sight
                .scroll(0.0, distance, page.layout_mut(), paper.as_ref());
            cx.notify();
        }
    }

    pub fn top(&self) -> f64 {
        self.page.as_ref().map_or(0.0, |page| page.layout().top())
    }

    fn take_finished_layout(&mut self, cx: &mut Context<Self>) {
        let page = self.page.as_mut();
        let has_news = page.is_some_and(|page| {
            let progress = page.layout_mut().take_finished();
            progress.changed || progress.finished
        });
        if has_news {
            cx.notify();
        }
    }

    fn load_picture(&self, asset: Arc<str>, cx: &mut Context<Self>) {
        let found = self.assets.get(&*asset).cloned();
        let decoding = cx.background_spawn(async move { found.as_ref().and_then(decoded) });
        cx.spawn(async move |preview, cx| {
            let bitmap = decoding.await;
            let picture = bitmap.map_or(PictureState::Missing, |bitmap| {
                PictureState::Ready(Arc::new(bitmap))
            });
            let _ = preview.update(cx, |preview, cx| {
                preview.pictures.set(&asset, picture);
                cx.notify();
            });
        })
        .detach();
    }

    fn frame(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<Frame> {
        let was_finished = self.page_count().is_some();
        let page = self.page.as_mut()?;
        let paper = page.paper().cloned();
        self.sight
            .resize(bounds.size.width.into(), bounds.size.height.into());
        self.sight
            .set_zoom(self.sight.zoom_to_width(paper.as_ref()));
        self.sight.settle(paper.as_ref());
        let was_at_top = page.layout().top() == 0.0;
        page.set_gap_between_pages(self.sight.gap_between_pages());
        page.fit(self.sight.column_width(), self.sight.layout_height());
        if was_at_top {
            page.layout_mut().scroll_to(0.0);
        }
        let pool = LayoutPool {
            background: cx.background_executor().clone(),
            app: cx.to_async(),
            view: cx.weak_entity(),
            take_finished: Self::take_finished_layout,
        };
        let layout = page.layout_mut();
        layout.continue_in_background(&pool, &(Arc::new(|| ()) as _));
        let wanted = self.pictures.start_loading(layout.visible_pictures());
        let request = FrameRequest {
            origin: self.sight.origin(paper.as_ref()),
            scale: window.scale_factor() * self.sight.zoom().scale(),
            palette: &PRINTED_PALETTE,
            overlays: Overlays::default(),
        };
        let frame = layout.frame_with_pictures(&request, &|asset| self.pictures.state_of(asset));
        for asset in wanted {
            self.load_picture(asset, cx);
        }
        if self.page_count().is_some() != was_finished {
            let preview = cx.entity();
            cx.defer(move |cx| preview.update(cx, |_, cx| cx.notify()));
        }
        Some(frame)
    }

    fn turn_wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.scroll_by(-f32::from(event.delta.pixel_delta(WHEEL_LINE).y), cx);
    }
}

impl Render for PagePreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let preview = cx.entity();
        let page = self.page.as_ref();
        let has_pages = page.is_none_or(|page| page.paper().is_some());
        let painter = self.painter.clone();
        div()
            .id("page-preview")
            .role(Role::Image)
            .aria_label("Preview")
            .size_full()
            .overflow_hidden()
            .bg(if has_pages {
                Theme::of(cx).desk
            } else {
                white()
            })
            .on_scroll(cx.listener(Self::turn_wheel))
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
