use crate::color::Premultiplied;
use crate::device::{DevicePoint, DeviceRectangle, Quarter};
use image::imageops::{self, FilterType};
use image::{ImageBuffer, Rgba};
use scribe_scene::{Color, FontData, Turn};
use swash::scale::image::Content;
use swash::scale::outline::Outline;
use swash::scale::{ScaleContext, Scaler, StrikeWith};
use swash::zeno::{Mask, Origin, Placement, Transform, Vector};
use swash::{FontRef, GlyphId, tag_from_bytes};

const BOLD_GROWTH: f32 = 1.0 / 24.0;
const CACHED_FONTS: usize = 32;
const LARGEST_SIZE: f32 = 4096.0;
const BASE_GLYPH_LIST_OFFSET_AT: usize = 14;
const FRAME_WIDTH: f32 = 0.9;
const FRAME_HEIGHT: f32 = 0.75;
const FRAME_LINE: f32 = 1.0 / 16.0;

type Pixels = ImageBuffer<Rgba<f32>, Vec<f32>>;

#[derive(Clone, Copy, Debug)]
pub struct GlyphRequest<'font> {
    pub font: &'font FontData,
    pub glyph: u32,
    pub size: f32,
    pub quarter: Quarter,
    pub turn: Turn,
    pub color: Color,
}

impl GlyphRequest<'_> {
    fn offset(&self) -> Vector {
        let fraction = self.quarter.fraction();
        match self.turn {
            Turn::None => Vector::new(fraction, 0.0),
            Turn::Up | Turn::Down => Vector::new(0.0, -fraction),
        }
    }

    fn slant(&self) -> Transform {
        Transform {
            yx: self.font.slant_degrees.to_radians().tan(),
            ..Transform::IDENTITY
        }
    }

    fn quarter_turn(&self) -> Transform {
        match self.turn {
            Turn::None => Transform::IDENTITY,
            Turn::Up => Transform::new(0.0, 1.0, -1.0, 0.0, 0.0, 0.0),
            Turn::Down => Transform::new(0.0, -1.0, 1.0, 0.0, 0.0, 0.0),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GlyphPixels {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

impl GlyphPixels {
    pub fn area_at(&self, pen: DevicePoint) -> DeviceRectangle {
        DeviceRectangle::new(
            pen.x + self.left,
            pen.y + self.top,
            self.width as i32,
            self.height as i32,
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rasterized {
    Pixels(GlyphPixels),
    Frame(GlyphPixels),
    Blank,
    Missing,
}

pub struct Rasterizer {
    context: ScaleContext,
}

impl Rasterizer {
    pub fn new() -> Self {
        Self {
            context: ScaleContext::with_max_entries(CACHED_FONTS),
        }
    }

    pub fn rasterize(&mut self, request: &GlyphRequest) -> Rasterized {
        self.draw(request).unwrap_or(Rasterized::Missing)
    }

    fn draw(&mut self, request: &GlyphRequest) -> Option<Rasterized> {
        if !(request.size > 0.0 && request.size <= LARGEST_SIZE) {
            return None;
        }
        let glyph = GlyphId::try_from(request.glyph).ok()?;
        let font = FontRef::from_index(
            request.font.bytes.as_ref().as_ref(),
            request.font.index as usize,
        )?;
        if let Some(layers) = self.color_outline(request, font, glyph) {
            return Some(fill_outline(&layers, request, font));
        }
        if let Some(pixels) = self.color_bitmap(request, font, glyph) {
            return Some(pixels);
        }
        let mut outline = self.scaler(request, font, true).scale_outline(glyph)?;
        if request.font.embolden {
            let strength = request.size * BOLD_GROWTH / 2.0;
            outline.embolden(strength, strength);
        }
        outline.transform(&request.slant().then(&request.quarter_turn()));
        let drawn = fill_outline(&outline, request, font);
        if drawn == Rasterized::Blank && has_color_paint(font, glyph) {
            return Some(empty_frame(request));
        }
        Some(drawn)
    }

    fn scaler<'a>(
        &'a mut self,
        request: &'a GlyphRequest,
        font: FontRef<'a>,
        hint: bool,
    ) -> Scaler<'a> {
        self.context
            .builder_with_id(font, [request.font.key, u64::from(request.font.index)])
            .size(request.size)
            .hint(hint)
            .normalized_coords(request.font.coordinates.iter())
            .build()
    }

    fn color_outline(
        &mut self,
        request: &GlyphRequest,
        font: FontRef,
        glyph: GlyphId,
    ) -> Option<Outline> {
        let mut outline = self
            .scaler(request, font, false)
            .scale_color_outline(glyph)?;
        outline.transform(&request.quarter_turn());
        Some(outline)
    }

    fn color_bitmap(
        &mut self,
        request: &GlyphRequest,
        font: FontRef,
        glyph: GlyphId,
    ) -> Option<Rasterized> {
        let strike = best_strike(font, glyph, request.size)?;
        let bitmap = self
            .context
            .builder_with_id(font, [request.font.key, u64::from(request.font.index)])
            .build()
            .scale_color_bitmap(glyph, StrikeWith::Index(strike.index))?;
        if bitmap.content != Content::Color {
            return None;
        }
        let Placement { width, height, .. } = bitmap.placement;
        let source = premultiplied_pixels(width, height, &bitmap.data)?;
        let factor = request.size / strike.size;
        let scaled = |length: u32| ((length as f32 * factor).round() as u32).max(1);
        let resized = imageops::resize(
            &source,
            scaled(width),
            scaled(height),
            FilterType::CatmullRom,
        );
        let left = (bitmap.placement.left as f32 * factor).round() as i32;
        let above_baseline = (bitmap.placement.top as f32 * factor).round() as i32;
        let pixels = turn_pixels(&resized, left, -above_baseline, request);
        Some(Rasterized::Pixels(pixels))
    }
}

struct Strike {
    index: u32,
    size: f32,
}

fn best_strike(font: FontRef, glyph: GlyphId, wanted: f32) -> Option<Strike> {
    let strikes = || {
        font.color_strikes()
            .zip(0..)
            .filter(|(strike, _)| strike.ppem() > 0 && strike.contains(glyph))
            .map(|(strike, index)| Strike {
                index,
                size: f32::from(strike.ppem()),
            })
    };
    let by_size = |left: &Strike, right: &Strike| left.size.total_cmp(&right.size);
    strikes()
        .filter(|strike| strike.size >= wanted)
        .min_by(by_size)
        .or_else(|| strikes().max_by(by_size))
}

fn premultiplied_pixels(width: u32, height: u32, rgba: &[u8]) -> Option<Pixels> {
    let channels = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|pixel| Premultiplied::from_rgba(*pixel).parts())
        .collect();
    Pixels::from_raw(width, height, channels)
}

fn turn_pixels(upright: &Pixels, left: i32, top: i32, request: &GlyphRequest) -> GlyphPixels {
    let (width, height) = (upright.width() as i32, upright.height() as i32);
    let (pixels, left, top) = match request.turn {
        Turn::None => (upright.clone(), left, top),
        Turn::Up => (imageops::rotate270(upright), top, -left - width),
        Turn::Down => (imageops::rotate90(upright), -top - height, left),
    };
    GlyphPixels {
        left,
        top,
        width: pixels.width(),
        height: pixels.height(),
        bgra: pixels
            .pixels()
            .flat_map(|pixel| {
                let Rgba(parts) = pixel;
                Premultiplied::from_parts(parts.map(|part| part.clamp(0.0, 1.0)))
                    .faded(request.color.alpha)
                    .to_straight_bgra()
            })
            .collect(),
    }
}

fn has_color_paint(font: FontRef, glyph: GlyphId) -> bool {
    base_glyphs_with_paint(font).is_some_and(|records| {
        let glyph_of = |record: &[u8; 6]| u16::from_be_bytes([record[0], record[1]]);
        records.binary_search_by_key(&glyph, glyph_of).is_ok()
    })
}

fn base_glyphs_with_paint<'a>(font: FontRef<'a>) -> Option<&'a [[u8; 6]]> {
    let table = font.table(tag_from_bytes(b"COLR"))?;
    let long = |bytes: &[u8]| {
        let (long, _) = bytes.split_first_chunk()?;
        usize::try_from(u32::from_be_bytes(*long)).ok()
    };
    let list_at = long(table.get(BASE_GLYPH_LIST_OFFSET_AT..)?)?;
    if table.first_chunk() == Some(&[0, 0]) || list_at == 0 {
        return None;
    }
    let list = table.get(list_at..)?;
    let (records, _) = list.get(4..)?.as_chunks();
    records.get(..long(list)?)
}

fn empty_frame(request: &GlyphRequest) -> Rasterized {
    let length = |share: f32| ((request.size * share).round() as u32).max(1);
    let (width, height) = (length(FRAME_WIDTH), length(FRAME_HEIGHT));
    let line = length(FRAME_LINE);
    let ink = Premultiplied::from_color(Color {
        alpha: 1.0,
        ..request.color
    });
    let frame = Pixels::from_fn(width, height, |x, y| {
        let distance = x.min(y).min(width - 1 - x).min(height - 1 - y);
        Rgba(if distance < line {
            ink.parts()
        } else {
            [0.0; 4]
        })
    });
    let left = length(FRAME_LINE) as i32;
    let pixels = turn_pixels(&frame, left, -(height as i32), request);
    Rasterized::Frame(pixels)
}

struct Coverage {
    placement: Placement,
    values: Vec<u8>,
    color: Premultiplied,
}

impl Coverage {
    fn bottom(&self) -> i32 {
        self.placement.top - self.placement.height as i32
    }

    fn right(&self) -> i32 {
        self.placement.left + self.placement.width as i32
    }

    fn is_empty(&self) -> bool {
        self.placement.width == 0 || self.placement.height == 0
    }
}

fn fill_outline(outline: &Outline, request: &GlyphRequest, font: FontRef) -> Rasterized {
    let palette = font.color_palettes().next();
    let text_color = Premultiplied::from_color(request.color);
    let layers: Vec<Coverage> = (0..outline.len())
        .filter_map(|index| outline.get(index))
        .map(|layer| {
            let color = layer
                .color_index()
                .and_then(|index| palette.map(|palette| palette.get(index)))
                .map(|color| Premultiplied::from_rgba(color).faded(request.color.alpha));
            let mut values = Vec::new();
            let placement = Mask::new(layer.path())
                .origin(Origin::BottomLeft)
                .offset(request.offset())
                .render_offset(request.offset())
                .inspect(|format, width, height| {
                    values.resize(format.buffer_size(width, height), 0);
                })
                .render_into(&mut values, None);
            Coverage {
                placement,
                values,
                color: color.unwrap_or(text_color),
            }
        })
        .filter(|layer| !layer.is_empty())
        .collect();
    combine(&layers).map_or(Rasterized::Blank, Rasterized::Pixels)
}

fn combine(layers: &[Coverage]) -> Option<GlyphPixels> {
    let left = layers.iter().map(|layer| layer.placement.left).min()?;
    let right = layers.iter().map(Coverage::right).max()?;
    let top = layers.iter().map(|layer| layer.placement.top).max()?;
    let bottom = layers.iter().map(Coverage::bottom).min()?;
    let width = (right - left) as usize;
    let height = (top - bottom) as usize;
    let mut pixels = vec![Premultiplied::default(); width * height];
    for layer in layers {
        let first_column = (layer.placement.left - left) as usize;
        let first_row = (top - layer.placement.top) as usize;
        let layer_width = layer.placement.width as usize;
        let rows = layer.values.chunks_exact(layer_width);
        let targets = pixels.chunks_exact_mut(width).skip(first_row);
        for (row, target) in rows.zip(targets) {
            for (coverage, pixel) in row.iter().zip(&mut target[first_column..]) {
                if *coverage > 0 {
                    *pixel = layer
                        .color
                        .faded(crate::color::unit(*coverage))
                        .over(*pixel);
                }
            }
        }
    }
    Some(GlyphPixels {
        left,
        top: -top,
        width: width as u32,
        height: height as u32,
        bgra: pixels
            .into_iter()
            .flat_map(Premultiplied::to_straight_bgra)
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::{GlyphPixels, GlyphRequest, Rasterized, Rasterizer};
    use crate::device::{Quarter, split_into_quarters};
    use crate::test_support::font::{
        BLOCK, EMOJI, NOT_IN_FONT, PAINTED, SPACE, bitmap_font, outline_font, painted_font,
        unreadable_font,
    };
    use scribe_scene::{Color, FontData, Turn};

    const BLUE: Color = Color::rgb(0, 0, 255);
    const BLUE_PIXEL: [u8; 4] = [255, 0, 0, 255];
    const RED_PIXEL: [u8; 4] = [0, 0, 255, 255];
    const GREEN_PIXEL: [u8; 4] = [0, 255, 0, 255];

    fn request(font: &FontData, glyph: u32) -> GlyphRequest<'_> {
        GlyphRequest {
            font,
            glyph,
            size: 10.0,
            quarter: Quarter::default(),
            turn: Turn::None,
            color: BLUE,
        }
    }

    fn pixels(request: &GlyphRequest) -> GlyphPixels {
        match Rasterizer::new().rasterize(request) {
            Rasterized::Pixels(pixels) => pixels,
            other => panic!("{other:?}"),
        }
    }

    fn pixel(image: &GlyphPixels, x: u32, y: u32) -> [u8; 4] {
        let start = ((y * image.width + x) * 4) as usize;
        image.bgra[start..start + 4].try_into().unwrap()
    }

    fn placement(image: &GlyphPixels) -> (i32, i32, u32, u32) {
        (image.left, image.top, image.width, image.height)
    }

    #[test]
    fn a_letter_stands_on_the_baseline_in_the_text_colour() {
        let font = outline_font();
        let image = pixels(&request(&font, BLOCK));
        assert_eq!(placement(&image), (1, -8, 4, 8));
        assert!(image.bgra.chunks(4).all(|pixel| pixel == BLUE_PIXEL));
    }

    #[test]
    fn a_quarter_pixel_moves_the_edge_but_not_the_text_colour() {
        let font = outline_font();
        let image = pixels(&GlyphRequest {
            quarter: split_into_quarters(0.25).1,
            ..request(&font, BLOCK)
        });
        assert_eq!(placement(&image), (1, -8, 5, 8));
        let [blue, green, red, alpha] = pixel(&image, 0, 4);
        assert_eq!([blue, green, red], [255, 0, 0]);
        assert!((189..=193).contains(&alpha), "{alpha}");
        assert!((62..=66).contains(&pixel(&image, 4, 4)[3]));
    }

    #[test]
    fn turned_letters_lie_on_the_side_the_text_reads_from() {
        let font = outline_font();
        let turned = |turn| {
            pixels(&GlyphRequest {
                turn,
                ..request(&font, BLOCK)
            })
        };
        assert_eq!(placement(&turned(Turn::Up)), (-8, -5, 8, 4));
        assert_eq!(placement(&turned(Turn::Down)), (0, 1, 8, 4));
    }

    #[test]
    fn a_turned_letter_keeps_its_quarter_along_the_reading_direction() {
        let font = outline_font();
        let image = pixels(&GlyphRequest {
            quarter: split_into_quarters(0.5).1,
            turn: Turn::Down,
            ..request(&font, BLOCK)
        });
        assert_eq!(placement(&image), (0, 1, 8, 5));
        assert!((126..=130).contains(&pixel(&image, 4, 0)[3]));
        assert!((126..=130).contains(&pixel(&image, 4, 4)[3]));
    }

    #[test]
    fn coloured_layers_use_the_palette_and_the_text_colour() {
        let font = outline_font();
        let image = pixels(&request(&font, EMOJI));
        assert_eq!(placement(&image), (0, -10, 10, 10));
        assert_eq!(pixel(&image, 8, 8), RED_PIXEL);
        assert_eq!(pixel(&image, 2, 3), BLUE_PIXEL);
    }

    #[test]
    fn moved_emoji_are_not_cut_off() {
        let font = outline_font();
        let image = pixels(&GlyphRequest {
            quarter: split_into_quarters(0.5).1,
            ..request(&font, EMOJI)
        });
        assert_eq!(placement(&image), (0, -10, 11, 10));
        assert!((126..=130).contains(&pixel(&image, 10, 8)[3]));
    }

    #[test]
    fn faded_text_fades_emoji_too() {
        let font = outline_font();
        let image = pixels(&GlyphRequest {
            color: BLUE.with_alpha(0.5),
            ..request(&font, EMOJI)
        });
        assert_eq!(pixel(&image, 8, 8), [0, 0, 255, 128]);
    }

    #[test]
    fn bitmap_emoji_are_scaled_and_keep_clean_edges() {
        let font = bitmap_font();
        let image = pixels(&request(&font, EMOJI));
        assert_eq!(placement(&image), (0, -10, 10, 10));
        assert_eq!(pixel(&image, 5, 1), GREEN_PIXEL);
        for pixel in image.bgra.chunks(4).filter(|pixel| pixel[3] > 0) {
            assert!(pixel[0] <= 1, "{pixel:?}");
        }
    }

    #[test]
    fn bitmap_emoji_turn_with_the_text() {
        let font = bitmap_font();
        let turned = |turn| {
            pixels(&GlyphRequest {
                turn,
                ..request(&font, EMOJI)
            })
        };
        let up = turned(Turn::Up);
        assert_eq!(placement(&up), (-10, -10, 10, 10));
        assert_eq!(pixel(&up, 1, 5), GREEN_PIXEL);
        let down = turned(Turn::Down);
        assert_eq!(placement(&down), (0, 0, 10, 10));
        assert_eq!(pixel(&down, 8, 5), GREEN_PIXEL);
    }

    #[test]
    fn emoji_that_only_have_a_paint_are_shown_as_a_frame() {
        let font = painted_font();
        let mut rasterizer = Rasterizer::new();
        let mut draw = |glyph, turn| {
            rasterizer.rasterize(&GlyphRequest {
                turn,
                size: 32.0,
                ..request(&font, glyph)
            })
        };
        let Rasterized::Frame(frame) = draw(PAINTED, Turn::None) else {
            panic!("no frame");
        };
        assert_eq!(placement(&frame), (2, -24, 29, 24));
        assert_eq!(pixel(&frame, 1, 12), BLUE_PIXEL);
        assert_eq!(pixel(&frame, 14, 12)[3], 0);
        let Rasterized::Frame(turned) = draw(PAINTED, Turn::Up) else {
            panic!("no turned frame");
        };
        assert_eq!((turned.width, turned.height), (24, 29));
        assert_eq!(draw(SPACE, Turn::None), Rasterized::Blank);
        assert!(matches!(draw(BLOCK, Turn::None), Rasterized::Pixels(_)));
    }

    #[test]
    fn made_up_bold_is_wider_and_made_up_italic_leans_right() {
        let plain_font = outline_font();
        let large = |font: FontData| {
            pixels(&GlyphRequest {
                size: 48.0,
                ..request(&font, BLOCK)
            })
        };
        let plain = large(plain_font.clone());
        let bold = large(FontData {
            embolden: true,
            ..plain_font.clone()
        });
        assert_eq!(bold.width, plain.width + 2);
        let italic = large(FontData {
            slant_degrees: 14.0,
            ..plain_font
        });
        let last_row = italic.height - 1;
        assert_eq!(pixel(&italic, italic.width - 1, last_row)[3], 0);
        assert_eq!(pixel(&italic, 0, 0)[3], 0);
        assert!(pixel(&italic, 1, last_row)[3] > 250);
    }

    #[test]
    fn spaces_are_blank_and_damaged_fonts_are_reported() {
        let mut rasterizer = Rasterizer::new();
        let font = outline_font();
        assert_eq!(
            rasterizer.rasterize(&request(&font, SPACE)),
            Rasterized::Blank
        );
        for glyph in [NOT_IN_FONT, u32::MAX] {
            assert_eq!(
                rasterizer.rasterize(&request(&font, glyph)),
                Rasterized::Missing
            );
        }
        assert_eq!(
            rasterizer.rasterize(&request(&unreadable_font(), BLOCK)),
            Rasterized::Missing
        );
        for size in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            let invalid = GlyphRequest {
                size,
                ..request(&font, BLOCK)
            };
            assert_eq!(rasterizer.rasterize(&invalid), Rasterized::Missing);
        }
    }
}
