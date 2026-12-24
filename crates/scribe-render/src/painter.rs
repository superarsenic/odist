use crate::canvas::Canvas;
use crate::device::{DevicePoint, DeviceRectangle, DeviceSpace, place_glyph};
use crate::error::PaintError;
use crate::glyph_cache::{CachedGlyph, GlyphCache};
use crate::pattern::pieces_of;
use crate::picture_cache::PictureCache;
use gpui::{Pixels, Point, Window};
use scribe_scene::{Frame, GlyphRun, LayerContent, Turn};

const GLYPH_REACH: f32 = 4.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PaintSummary {
    pub fills: usize,
    pub pictures: usize,
    pub glyphs: usize,
    pub missing_glyphs: usize,
    pub new_glyph_images: usize,
}

pub struct FramePainter {
    glyphs: GlyphCache,
    pictures: PictureCache,
}

impl Default for FramePainter {
    fn default() -> Self {
        Self::new()
    }
}

impl FramePainter {
    pub fn new() -> Self {
        Self {
            glyphs: GlyphCache::new(),
            pictures: PictureCache::default(),
        }
    }

    pub fn cached_images(&self) -> usize {
        self.glyphs.len() + self.pictures.len()
    }

    pub fn paint(
        &mut self,
        frame: &Frame,
        origin: Point<Pixels>,
        window: &mut Window,
    ) -> Result<PaintSummary, PaintError> {
        let device = |value: Pixels| (f32::from(value) * window.scale_factor()).round() as i32;
        let origin = DevicePoint {
            x: device(origin.x),
            y: device(origin.y),
        };
        self.paint_on(window, frame, origin)
    }

    pub(crate) fn paint_on(
        &mut self,
        canvas: &mut impl Canvas,
        frame: &Frame,
        origin: DevicePoint,
    ) -> Result<PaintSummary, PaintError> {
        let made_before = self.glyphs.made();
        let mut pass = Pass {
            painter: self,
            space: DeviceSpace {
                scale: frame.scale(),
                origin,
            },
            visible: canvas.visible(),
            summary: PaintSummary::default(),
            first_error: None,
        };
        for (_, content) in frame.layers() {
            pass.areas(canvas, content);
            pass.pictures(canvas, content);
            pass.text(canvas, content);
        }
        let Pass {
            mut summary,
            first_error,
            ..
        } = pass;
        summary.new_glyph_images = self.glyphs.made() - made_before;
        self.glyphs.finish_frame();
        self.pictures.finish_frame();
        first_error.map_or(Ok(summary), Err)
    }
}

struct Pass<'painter> {
    painter: &'painter mut FramePainter,
    space: DeviceSpace,
    visible: DeviceRectangle,
    summary: PaintSummary,
    first_error: Option<PaintError>,
}

impl Pass<'_> {
    fn note(&mut self, result: Result<(), PaintError>) -> bool {
        match result {
            Ok(()) => true,
            Err(error) => {
                self.first_error.get_or_insert(error);
                false
            }
        }
    }

    fn areas(&mut self, canvas: &mut impl Canvas, content: &LayerContent) {
        if content.fills.is_empty() && content.lines.is_empty() {
            return;
        }
        canvas.layer(|canvas| {
            for fill in &content.fills {
                if let Some(area) = self.space.snap(fill.area) {
                    self.fill(canvas, area, fill.color);
                }
            }
            for line in &content.lines {
                if let Some(area) = self.space.snap(line.area) {
                    for piece in pieces_of(area, line.pattern) {
                        self.fill(canvas, piece, line.color);
                    }
                }
            }
        });
    }

    fn fill(
        &mut self,
        canvas: &mut impl Canvas,
        area: DeviceRectangle,
        color: scribe_scene::Color,
    ) {
        if area.touches(&self.visible) {
            canvas.fill(area, color);
            self.summary.fills += 1;
        }
    }

    fn pictures(&mut self, canvas: &mut impl Canvas, content: &LayerContent) {
        for picture in &content.pictures {
            let Some(area) = self.space.snap(picture.area) else {
                continue;
            };
            if !area.touches(&self.visible) {
                continue;
            }
            let image = self
                .painter
                .pictures
                .get(picture, area.width as u32, area.height as u32);
            canvas.layer(|canvas| {
                let shown = image.and_then(|image| canvas.image(area, &image));
                if self.note(shown) {
                    self.summary.pictures += 1;
                }
            });
        }
    }

    fn text(&mut self, canvas: &mut impl Canvas, content: &LayerContent) {
        if content.glyphs.is_empty() {
            return;
        }
        canvas.layer(|canvas| {
            for run in &content.glyphs {
                self.run(canvas, run);
            }
        });
    }

    fn run(&mut self, canvas: &mut impl Canvas, run: &GlyphRun) {
        let size = run.size * self.space.scale;
        let reach = Reach::new(self.visible, size);
        let mut rejected = None;
        let mut glyphs = self.painter.glyphs.run(run, size);
        for glyph in run.glyphs.iter() {
            let (x, y) = turned(glyph.x, glyph.y, run.turn);
            let x = self.space.x(run.origin.x + x);
            let y = self.space.y(run.origin.y + y);
            if !reach.contains(x, y) {
                continue;
            }
            let (pen, quarter) = place_glyph(x, y, run.turn);
            let cached = glyphs.get(glyph.glyph, quarter);
            match cached {
                CachedGlyph::Image(glyph) | CachedGlyph::Frame(glyph) => {
                    let area = glyph.area_at(pen);
                    if !area.touches(&self.visible) {
                        continue;
                    }
                    match canvas.image(area, &glyph.image) {
                        Ok(()) if matches!(cached, CachedGlyph::Frame(_)) => {
                            self.summary.missing_glyphs += 1;
                        }
                        Ok(()) => self.summary.glyphs += 1,
                        Err(error) => {
                            rejected.get_or_insert(error);
                        }
                    }
                }
                CachedGlyph::Blank => {}
                CachedGlyph::Missing => self.summary.missing_glyphs += 1,
            }
        }
        self.note(rejected.map_or(Ok(()), Err));
    }
}

fn turned(along: f32, down: f32, turn: Turn) -> (f32, f32) {
    match turn {
        Turn::None => (along, down),
        Turn::Up => (down, -along),
        Turn::Down => (-down, along),
    }
}

struct Reach {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

impl Reach {
    fn new(visible: DeviceRectangle, size: f32) -> Self {
        let margin = size * GLYPH_REACH;
        Self {
            left: visible.x as f32 - margin,
            top: visible.y as f32 - margin,
            right: visible.right() as f32 + margin,
            bottom: visible.bottom() as f32 + margin,
        }
    }

    fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.left && x <= self.right && y >= self.top && y <= self.bottom
    }
}

#[cfg(test)]
mod tests {
    use super::{FramePainter, PaintSummary};
    use crate::device::DevicePoint;
    use crate::error::PaintError;
    use crate::test_support::font::{
        BLOCK, NOT_IN_FONT, PAINTED, SPACE, outline_font, painted_font, unreadable_font,
    };
    use crate::test_support::paper::Paper;
    use crate::test_support::scene::run_of;
    use scribe_scene::{
        Bitmap, Color, Fill, Frame, GlyphRun, Layer, LinePattern, PatternedLine, Picture,
        PlacedGlyph, Point, Rectangle, Turn,
    };
    use std::sync::Arc;

    const RED: Color = Color::rgb(255, 0, 0);
    const GREEN: Color = Color::rgb(0, 255, 0);
    const BLUE: Color = Color::rgb(0, 0, 255);
    const WHITE: [u8; 3] = [255; 3];
    const ORIGIN: DevicePoint = DevicePoint { x: 0, y: 0 };

    fn paint(frame: &Frame, paper: &mut Paper) -> PaintSummary {
        FramePainter::new().paint_on(paper, frame, ORIGIN).unwrap()
    }

    fn fill(area: Rectangle, color: Color) -> Fill {
        Fill { area, color }
    }

    fn picture(color: [u8; 4], area: Rectangle) -> Picture {
        Picture {
            bitmap: Arc::new(Bitmap {
                width: 1,
                height: 1,
                rgba: color.to_vec(),
            }),
            area,
            turn: Turn::None,
        }
    }

    fn letter_at(x: f32, y: f32, color: Color) -> GlyphRun {
        GlyphRun {
            origin: Point { x, y },
            color,
            ..run_of(outline_font(), &[BLOCK])
        }
    }

    #[test]
    fn inside_a_layer_text_lies_on_pictures_and_pictures_on_fills() {
        let mut frame = Frame::new(1.0);
        let content = frame.layer_mut(Layer::Text);
        content.glyphs.push(letter_at(10.0, 20.0, BLUE));
        content.pictures.push(picture(
            [255, 0, 0, 255],
            Rectangle::new(8.0, 0.0, 10.0, 30.0),
        ));
        content
            .fills
            .push(fill(Rectangle::new(0.0, 0.0, 30.0, 30.0), GREEN));
        let mut paper = Paper::new(30, 30);
        let summary = paint(&frame, &mut paper);
        assert_eq!(paper.pixel(2, 15), [0, 255, 0]);
        assert_eq!(paper.pixel(9, 15), [255, 0, 0]);
        assert_eq!(paper.pixel(12, 15), [0, 0, 255]);
        assert_eq!(
            summary,
            PaintSummary {
                fills: 1,
                pictures: 1,
                glyphs: 1,
                missing_glyphs: 0,
                new_glyph_images: 1
            }
        );
    }

    #[test]
    fn layers_cover_each_other_in_their_order() {
        let area = Rectangle::new(0.0, 0.0, 30.0, 30.0);
        let mut frame = Frame::new(1.0);
        frame
            .layer_mut(Layer::Input)
            .fills
            .push(fill(Rectangle::new(0.0, 0.0, 12.0, 30.0), RED));
        frame
            .layer_mut(Layer::Text)
            .glyphs
            .push(letter_at(10.0, 20.0, BLUE));
        frame
            .layer_mut(Layer::Selection)
            .fills
            .push(fill(area, GREEN));
        let mut paper = Paper::new(30, 30);
        paint(&frame, &mut paper);
        assert_eq!(paper.pixel(11, 15), [255, 0, 0]);
        assert_eq!(paper.pixel(13, 15), [0, 0, 255]);
        assert_eq!(paper.pixel(20, 15), [0, 255, 0]);
    }

    #[test]
    fn letters_and_fills_are_sharp_at_every_display_scale() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let size = 40.0 / scale;
            let mut frame = Frame::new(scale);
            frame.layer_mut(Layer::Text).glyphs.push(GlyphRun {
                size,
                ..letter_at(8.0 / scale, 60.0 / scale, BLUE)
            });
            frame.layer_mut(Layer::Shading).fills.push(fill(
                Rectangle::new(33.3 / scale, 0.0, 20.4 / scale, 20.0 / scale),
                RED,
            ));
            let mut paper = Paper::new(80, 80);
            paint(&frame, &mut paper);
            assert_eq!(
                paper.area_of([0, 0, 255]),
                Some((12, 28, 16, 32)),
                "{scale}"
            );
            assert_eq!(paper.area_of([255, 0, 0]), Some((33, 0, 21, 20)), "{scale}");
            assert_eq!(paper.other_pixels(&[[0, 0, 255], [255, 0, 0], WHITE]), 0);
        }
    }

    #[test]
    fn turned_text_runs_up_and_down_from_its_origin() {
        let turned = |turn| {
            let mut frame = Frame::new(1.0);
            let glyphs = [0.0, 20.0].map(|x| PlacedGlyph {
                glyph: BLOCK,
                x,
                y: 0.0,
            });
            frame.layer_mut(Layer::Text).glyphs.push(GlyphRun {
                turn,
                glyphs: glyphs.into(),
                ..letter_at(40.0, 40.0, BLUE)
            });
            let mut paper = Paper::new(80, 80);
            assert_eq!(paint(&frame, &mut paper).glyphs, 2);
            paper.area_of([0, 0, 255])
        };
        assert_eq!(turned(Turn::Up), Some((32, 15, 8, 24)));
        assert_eq!(turned(Turn::Down), Some((40, 41, 8, 24)));
    }

    #[test]
    fn patterned_lines_leave_gaps() {
        let mut frame = Frame::new(1.0);
        frame.layer_mut(Layer::Borders).lines.push(PatternedLine {
            area: Rectangle::new(0.0, 4.0, 9.0, 1.0),
            color: RED,
            pattern: LinePattern::Dotted,
        });
        let mut paper = Paper::new(10, 10);
        assert_eq!(paint(&frame, &mut paper).fills, 5);
        assert_eq!(paper.pixel(0, 4), [255, 0, 0]);
        assert_eq!(paper.pixel(1, 4), WHITE);
        assert_eq!(paper.pixel(2, 4), [255, 0, 0]);
    }

    #[test]
    fn scrolled_away_content_costs_no_images() {
        let mut frame = Frame::new(1.0);
        let content = frame.layer_mut(Layer::Text);
        content.glyphs.push(letter_at(10.0, 5000.0, BLUE));
        content
            .fills
            .push(fill(Rectangle::new(0.0, 5000.0, 10.0, 10.0), RED));
        content.pictures.push(picture(
            [0, 0, 0, 255],
            Rectangle::new(0.0, -90.0, 10.0, 10.0),
        ));
        assert_eq!(
            paint(&frame, &mut Paper::new(50, 50)),
            PaintSummary::default()
        );
    }

    #[test]
    fn scrolling_by_whole_pixels_reuses_every_image() {
        let mut frame = Frame::new(1.25);
        let content = frame.layer_mut(Layer::Text);
        for letter in 0..8 {
            let x = 3.0 + letter as f32 * 5.13;
            content.glyphs.push(letter_at(x, 20.0, BLUE));
        }
        let mut painter = FramePainter::new();
        let mut paper = Paper::new(100, 100);
        let first = painter.paint_on(&mut paper, &frame, ORIGIN).unwrap();
        let down = DevicePoint { x: 0, y: 17 };
        let second = painter.paint_on(&mut paper, &frame, down).unwrap();
        assert!(first.new_glyph_images > 0);
        assert_eq!(second.glyphs, 8);
        assert_eq!(second.new_glyph_images, 0);
    }

    #[test]
    fn letters_that_cannot_be_drawn_are_counted() {
        let mut frame = Frame::new(1.0);
        let content = frame.layer_mut(Layer::Text);
        content
            .glyphs
            .push(run_of(outline_font(), &[SPACE, NOT_IN_FONT]));
        content.glyphs.push(run_of(unreadable_font(), &[BLOCK]));
        let summary = paint(&frame, &mut Paper::new(50, 50));
        assert_eq!((summary.glyphs, summary.missing_glyphs), (0, 2));
    }

    #[test]
    fn a_frame_for_a_letter_is_drawn_and_counted_as_missing() {
        let mut frame = Frame::new(1.0);
        let run = GlyphRun {
            origin: Point { x: 5.0, y: 40.0 },
            size: 32.0,
            color: BLUE,
            ..run_of(painted_font(), &[PAINTED])
        };
        frame.layer_mut(Layer::Text).glyphs.push(run);
        let mut paper = Paper::new(50, 50);
        let summary = paint(&frame, &mut paper);
        assert_eq!((summary.glyphs, summary.missing_glyphs), (0, 1));
        assert_ne!(paper.pixel(8, 30), WHITE);
        assert_eq!(paper.pixel(21, 30), WHITE);
    }

    #[test]
    fn a_damaged_picture_is_reported_and_the_rest_still_drawn() {
        let mut frame = Frame::new(1.0);
        let area = Rectangle::new(0.0, 0.0, 10.0, 10.0);
        frame.layer_mut(Layer::Shading).pictures.push(Picture {
            bitmap: Arc::new(Bitmap {
                width: 9,
                height: 9,
                rgba: vec![0; 4],
            }),
            ..picture([0; 4], area)
        });
        frame.layer_mut(Layer::Text).fills.push(fill(area, RED));
        let mut paper = Paper::new(10, 10);
        let result = FramePainter::new().paint_on(&mut paper, &frame, ORIGIN);
        assert!(matches!(result, Err(PaintError::DamagedPicture { .. })));
        assert_eq!(paper.pixel(5, 5), [255, 0, 0]);
    }
}
