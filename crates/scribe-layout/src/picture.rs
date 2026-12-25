use crate::units::layout_units;
use crate::written::estimated_line_height;
use scribe_core::{InlineObject, Node, NodeKind, ResolvedStyles, StyleRef, Text};
use scribe_text::ObjectBox;
use std::sync::Arc;

const ASSET: &str = "asset";
const PIXEL_WIDTH: &str = "pixelWidth";
const PIXEL_HEIGHT: &str = "pixelHeight";
const PICTURE_OBJECT: &str = "scribe.core/image";
const HEIGHT: &str = "height";
const POSITION: &str = "position";
const CENTERED: &str = "center";
const SMALLEST_HEIGHT: f32 = 25.0;
const LARGEST_HEIGHT: f32 = 4_000.0;
const AS_HIGH_AS_TEXT: f32 = 100.0;
const MIDDLE_OF_TEXT: f32 = 0.35;
const WIDTH: &str = "width";
const MAX_PIXELS: u64 = 65_535;
const SMALLEST_WIDTH: f32 = 5.0;
const FULL_WIDTH: f32 = 100.0;
const LINES_AROUND_INNER_PICTURE: f32 = 4.0;
const SLACK: f32 = 1.0;
const SMALLEST_SIDE: f32 = 1.0;

pub(crate) fn has_pictures_in_text(node: &Node) -> bool {
    let runs = node.text().map_or(&[][..], Text::runs);
    let mut objects = runs.iter().filter_map(|run| run.marks.object.as_deref());
    objects.any(|object| &*object.kind == PICTURE_OBJECT)
}

pub(crate) fn is_picture(node: &Node) -> bool {
    Picture::of(node).is_some()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Size {
    pub(crate) width: f32,
    pub(crate) height: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Picture {
    pub(crate) asset: Arc<str>,
    pub(crate) pixels: Size,
    percent: Option<f32>,
}

impl Picture {
    pub(crate) fn of(node: &Node) -> Option<Self> {
        if node.kind != NodeKind::Image {
            return None;
        }
        let field = |name| node.attributes.get(name);
        let percent = field(WIDTH).and_then(|width| width.as_f64());
        Some(Self {
            asset: field(ASSET)?.as_str()?.into(),
            pixels: Size {
                width: pixels(field(PIXEL_WIDTH).and_then(|pixels| pixels.as_u64()))?,
                height: pixels(field(PIXEL_HEIGHT).and_then(|pixels| pixels.as_u64()))?,
            },
            percent: percent
                .filter(|percent| *percent > 0.0)
                .map(|percent| (percent as f32).clamp(SMALLEST_WIDTH, FULL_WIDTH)),
        })
    }

    pub(crate) fn column_for(&self, width: f32) -> f32 {
        self.percent
            .map_or(width, |percent| width * FULL_WIDTH / percent)
    }

    pub(crate) fn size(&self, available: f32, tallest: Option<f32>) -> Size {
        let Size { width, height } = self.pixels;
        let wanted = match self.percent {
            Some(percent) => available * percent / FULL_WIDTH,
            None => available.min(width),
        };
        let widest = tallest.map_or(wanted, |tallest| wanted.min(tallest * width / height));
        Size {
            width: widest.max(SMALLEST_SIDE),
            height: (widest * height / width).max(SMALLEST_SIDE),
        }
    }
}

fn pixels(stored: Option<u64>) -> Option<f32> {
    let is_possible = |pixels: &u64| (1..=MAX_PIXELS).contains(pixels);
    stored.filter(is_possible).map(|pixels| pixels as f32)
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PictureInText {
    pub(crate) asset: Arc<str>,
    pixels: Size,
    percent: f32,
    is_centered: bool,
}

impl PictureInText {
    pub(crate) fn of(object: &InlineObject) -> Option<Self> {
        if &*object.kind != PICTURE_OBJECT {
            return None;
        }
        let field = |name| object.data.get(name);
        let percent = field(HEIGHT).and_then(|height| height.as_f64());
        Some(Self {
            asset: field(ASSET)?.as_str()?.into(),
            pixels: Size {
                width: pixels(field(PIXEL_WIDTH).and_then(|pixels| pixels.as_u64()))?,
                height: pixels(field(PIXEL_HEIGHT).and_then(|pixels| pixels.as_u64()))?,
            },
            percent: percent
                .filter(|percent| *percent > 0.0)
                .map_or(AS_HIGH_AS_TEXT, |percent| {
                    (percent as f32).clamp(SMALLEST_HEIGHT, LARGEST_HEIGHT)
                }),
            is_centered: field(POSITION).and_then(|position| position.as_str()) == Some(CENTERED),
        })
    }

    pub(crate) fn object_box(
        &self,
        text_size: f32,
        available: f32,
        tallest: Option<f32>,
    ) -> ObjectBox {
        let shape = self.pixels.width / self.pixels.height;
        let height = (text_size * self.percent / AS_HIGH_AS_TEXT)
            .min(tallest.unwrap_or(f32::INFINITY))
            .min(available / shape)
            .max(SMALLEST_SIDE);
        let ascent = if self.is_centered {
            height / 2.0 + text_size * MIDDLE_OF_TEXT
        } else {
            height
        };
        ObjectBox {
            width: (height * shape).min(available).max(SMALLEST_SIDE),
            ascent,
            descent: height - ascent,
        }
    }
}

pub(crate) fn tallest_in_text(styles: &ResolvedStyles, tallest: f32) -> f32 {
    let line = line_of_body_text(styles);
    (tallest - line).max(line)
}

pub(crate) fn line_of_body_text(styles: &ResolvedStyles) -> f32 {
    let look = styles.paragraph(StyleRef::Body);
    estimated_line_height(look, layout_units(look.font_size))
}

pub(crate) struct Surroundings {
    pub(crate) spaces: f32,
    pub(crate) caption: f32,
    pub(crate) is_inside_a_frame: bool,
}

impl Surroundings {
    pub(crate) fn tallest_picture(&self, styles: &ResolvedStyles, column_height: f32) -> f32 {
        let line = line_of_body_text(styles);
        let around = if self.is_inside_a_frame {
            LINES_AROUND_INNER_PICTURE * line
        } else {
            0.0
        };
        (column_height - self.spaces - self.caption - around - SLACK).max(line)
    }
}
