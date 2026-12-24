use crate::FramePainter;
use crate::device::DevicePoint;
use crate::glyph_cache::IDLE_FRAMES;
use crate::test_support::font::{BLOCK, EMOJI, outline_font};
use crate::test_support::paper::Paper;
use crate::test_support::scene::run_of;
use gpui::{
    AnyWindowHandle, App, AppContext, AtlasKey, AtlasTextureId, AtlasTile, Context, DevicePixels,
    Entity, HeadlessAppContext, HeadlessAtlas, IntoElement, NoopTextSystem, PlatformAtlas,
    PlatformHeadlessRenderer, PolychromeSprite, Render, Scene, Size, Styled, Window, WindowHandle,
    canvas, px, size,
};
use image::RgbaImage;
use scribe_scene::{
    Bitmap, Color, Fill, Frame, GlyphRun, Layer, LinePattern, PatternedLine, Picture, Point,
    Rectangle, Turn,
};
use std::borrow::Cow;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

const SIDE: f32 = 120.0;
#[cfg(target_os = "windows")]
const RESIZE_CHECK: std::time::Duration = std::time::Duration::from_millis(5);

struct FrameView {
    frame: Rc<Frame>,
    painter: Rc<RefCell<FramePainter>>,
}

impl FrameView {
    fn new(frame: Frame) -> Self {
        Self {
            frame: Rc::new(frame),
            painter: Rc::new(RefCell::new(FramePainter::new())),
        }
    }
}

impl Render for FrameView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let frame = self.frame.clone();
        let painter = self.painter.clone();
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                painter
                    .borrow_mut()
                    .paint(&frame, bounds.origin, window)
                    .unwrap();
            },
        )
        .size_full()
    }
}

#[derive(Default)]
struct CountingAtlas {
    tiles: HeadlessAtlas,
    images: Mutex<Vec<AtlasKey>>,
}

impl CountingAtlas {
    fn len(&self) -> usize {
        self.images.lock().unwrap().len()
    }
}

impl PlatformAtlas for CountingAtlas {
    fn get_or_insert_with<'a>(
        &self,
        key: AtlasKey,
        build: &mut dyn FnMut() -> gpui::Result<Option<(Size<DevicePixels>, Cow<'a, [u8]>)>>,
    ) -> gpui::Result<Option<AtlasTile>> {
        let mut images = self.images.lock().unwrap();
        if !images.contains(&key) {
            images.push(key.clone());
        }
        self.tiles.get_or_insert_with(key, build)
    }

    fn remove(&self, key: &AtlasKey) {
        self.images.lock().unwrap().retain(|image| image != key);
        self.tiles.remove(key);
    }

    fn remove_where(&self, predicate: &mut dyn FnMut(&AtlasKey) -> bool) {
        self.images
            .lock()
            .unwrap()
            .retain(|image| !predicate(image));
    }

    fn texture_bytes(&self, texture: AtlasTextureId) -> usize {
        self.tiles.texture_bytes(texture)
    }

    fn take_glyphs_invalidated(&self) -> bool {
        self.tiles.take_glyphs_invalidated()
    }
}

#[derive(Clone, Default)]
struct Recorder {
    atlas: Arc<CountingAtlas>,
    sprites: Rc<RefCell<Vec<PolychromeSprite>>>,
}

impl PlatformHeadlessRenderer for Recorder {
    fn render_scene_to_image(
        &mut self,
        scene: &Scene,
        size: Size<DevicePixels>,
    ) -> gpui::Result<RgbaImage> {
        *self.sprites.borrow_mut() = scene.polychrome_sprites.clone();
        Ok(RgbaImage::new(size.width.0 as u32, size.height.0 as u32))
    }

    fn render_scene(&mut self, _: &Scene, _: Size<DevicePixels>) -> gpui::Result<()> {
        Ok(())
    }

    fn sprite_atlas(&self) -> Arc<dyn PlatformAtlas> {
        self.atlas.clone()
    }
}

struct Stage {
    cx: HeadlessAppContext,
    window: WindowHandle<FrameView>,
    recorder: Recorder,
}

impl Stage {
    fn new(frame: Frame) -> Self {
        let recorder = Recorder::default();
        let shared = recorder.clone();
        let mut cx = HeadlessAppContext::with_platform(
            Arc::new(NoopTextSystem::new()),
            Arc::new(()),
            move || Ok(Some(Box::new(shared.clone()))),
        );
        let window = cx
            .open_window(size(px(SIDE), px(SIDE)), |_, cx| {
                cx.new(|_| FrameView::new(frame))
            })
            .unwrap();
        Self {
            cx,
            window,
            recorder,
        }
    }

    fn show(&mut self, frame: Frame) {
        let window = self.window;
        self.cx
            .update(|cx| window.update(cx, |view, _, _| view.frame = Rc::new(frame)))
            .unwrap();
    }

    fn draw(&mut self) {
        let window = self.window;
        self.cx
            .update(|cx| window.update(cx, |_, _, cx| cx.notify()))
            .unwrap();
        self.cx
            .update_window(window.into(), |_, window, cx| shoot(window, cx))
            .unwrap();
    }

    fn images_in_atlas(&self) -> usize {
        self.recorder.atlas.len()
    }
}

fn frame_with_letter(size: f32) -> Frame {
    let mut frame = Frame::new(1.0);
    frame.layer_mut(Layer::Text).glyphs.push(GlyphRun {
        size,
        ..run_of(outline_font(), &[BLOCK])
    });
    frame
}

fn redraw(window: &mut Window, cx: &mut App) {
    window.draw(cx).clear(cx);
}

#[test]
fn unused_glyph_images_leave_the_atlas_of_gpui() {
    let mut stage = Stage::new(frame_with_letter(10.0));
    stage.draw();
    assert_eq!(stage.images_in_atlas(), 1);
    stage.show(frame_with_letter(20.0));
    stage.draw();
    assert_eq!(stage.images_in_atlas(), 2);
    for _ in 0..=IDLE_FRAMES {
        stage.draw();
    }
    assert_eq!(stage.images_in_atlas(), 1);
}

#[test]
fn every_image_pixel_gets_one_screen_pixel_at_every_display_scale() {
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let mut stage = Stage::new(colourful_frame(scale));
        stage
            .cx
            .simulate_window_scale_factor_change(stage.window.into(), scale);
        stage.draw();
        let sprites = stage.recorder.sprites.borrow();
        assert_eq!(sprites.len(), 7);
        for sprite in sprites.iter() {
            let shown = sprite.bounds.map(gpui::ScaledPixels::as_f32);
            let made = sprite.tile.bounds.size.map(|side| side.0 as f32);
            assert_eq!(shown.size, made, "{scale}");
            assert_eq!(shown.origin, shown.origin.map(f32::round), "{scale}");
        }
    }
}

fn colourful_frame(scale: f32) -> Frame {
    let pixels = |value: f32| value / scale;
    let area =
        |x, y, width, height| Rectangle::new(pixels(x), pixels(y), pixels(width), pixels(height));
    let mut frame = Frame::new(scale);
    frame.layer_mut(Layer::Sheets).fills.push(Fill {
        area: area(0.0, 0.0, 500.0, 500.0),
        color: Color::rgb(250, 240, 200),
    });
    frame.layer_mut(Layer::Selection).fills.push(Fill {
        area: area(5.0, 5.0, 60.0, 40.0),
        color: Color::rgb(0, 90, 255).with_alpha(0.3),
    });
    frame.layer_mut(Layer::Borders).lines.push(PatternedLine {
        area: area(5.0, 50.0, 90.0, 3.0),
        color: Color::rgb(200, 0, 100),
        pattern: LinePattern::Dashed,
    });
    frame.layer_mut(Layer::Shading).pictures.push(Picture {
        bitmap: Arc::new(Bitmap {
            width: 2,
            height: 1,
            rgba: vec![255, 0, 0, 128, 0, 255, 0, 255],
        }),
        area: area(70.0, 10.0, 2.0, 1.0),
        turn: Turn::None,
    });
    let text = frame.layer_mut(Layer::Text);
    for (turn, x, y) in [
        (Turn::None, 10.3, 30.0),
        (Turn::Up, 30.0, 95.6),
        (Turn::Down, 60.0, 60.4),
    ] {
        text.glyphs.push(GlyphRun {
            size: pixels(17.0),
            turn,
            color: Color::rgb(20, 60, 30).with_alpha(0.8),
            origin: Point {
                x: pixels(x),
                y: pixels(y),
            },
            ..run_of(outline_font(), &[BLOCK, EMOJI])
        });
    }
    frame
}

struct Shot {
    scale: f32,
    pixels: RgbaImage,
}

fn view_of(
    frame: impl FnOnce(f32) -> Frame,
) -> impl FnOnce(&mut Window, &mut App) -> Entity<FrameView> {
    move |window, cx| {
        let frame = frame(window.scale_factor());
        cx.new(|_| FrameView::new(frame))
    }
}

fn shoot(window: &mut Window, cx: &mut App) -> Shot {
    redraw(window, cx);
    Shot {
        scale: window.scale_factor(),
        pixels: window.render_to_image().unwrap(),
    }
}

#[cfg(target_os = "windows")]
fn shot_of(frame: impl FnOnce(f32) -> Frame + 'static) -> Shot {
    let result = Rc::new(RefCell::new(None));
    let slot = result.clone();
    gpui_platform::application().run(move |cx| {
        let options = gpui::WindowOptions {
            window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                origin: gpui::Point::default(),
                size: size(px(SIDE), px(SIDE)),
            })),
            titlebar: None,
            focus: false,
            show: false,
            ..Default::default()
        };
        let window = cx.open_window(options, view_of(frame));
        cx.spawn(async move |cx| {
            let window: AnyWindowHandle = window.await.unwrap().into();
            let wanted = size(px(SIDE), px(SIDE));
            let resize = |cx: &mut gpui::AsyncApp| {
                cx.update_window(window, |_, window, _| {
                    window.resize(wanted);
                    window.viewport_size() == wanted
                })
                .unwrap()
            };
            while !resize(cx) {
                cx.background_executor().timer(RESIZE_CHECK).await;
            }
            let shot = cx
                .update_window(window, |_, window, cx| shoot(window, cx))
                .unwrap();
            *slot.borrow_mut() = Some(shot);
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
    result.take().unwrap()
}

#[cfg(not(target_os = "windows"))]
fn shot_of(frame: impl FnOnce(f32) -> Frame + 'static) -> Shot {
    let mut cx = HeadlessAppContext::with_platform(
        Arc::new(NoopTextSystem::new()),
        Arc::new(()),
        gpui_platform::current_headless_renderer,
    );
    let window: AnyWindowHandle = cx
        .open_window(size(px(SIDE), px(SIDE)), view_of(frame))
        .unwrap()
        .into();
    cx.update_window(window, |_, window, cx| shoot(window, cx))
        .unwrap()
}

#[test]
fn gpui_shows_exactly_the_pixels_we_made() {
    let shot = shot_of(colourful_frame);
    let side = 100;
    assert_eq!(shot.pixels.width(), (SIDE * shot.scale) as u32);
    let mut paper = Paper::new(side, side);
    let summary = FramePainter::new()
        .paint_on(
            &mut paper,
            &colourful_frame(shot.scale),
            DevicePoint::default(),
        )
        .unwrap();
    assert_eq!((summary.glyphs, summary.pictures), (6, 1));
    for y in 0..side {
        for x in 0..side {
            let shown = shot.pixels.get_pixel(x as u32, y as u32).0;
            let expected = paper.pixel(x, y);
            let difference = (0..3)
                .map(|part| shown[part].abs_diff(expected[part]))
                .max();
            assert!(
                difference <= Some(2),
                "({x}, {y}): shown {shown:?}, expected {expected:?}, scale {}",
                shot.scale
            );
        }
    }
}
