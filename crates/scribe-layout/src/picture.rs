use crate::units::layout_units;
use crate::written::estimated_line_height;
use scribe_core::{Node, NodeKind, ResolvedStyles, StyleRef};
use std::sync::Arc;

const ASSET: &str = "asset";
const PIXEL_WIDTH: &str = "pixelWidth";
const PIXEL_HEIGHT: &str = "pixelHeight";
const WIDTH: &str = "width";
const MAX_PIXELS: u64 = 65_535;
const SMALLEST_WIDTH: f32 = 5.0;
const FULL_WIDTH: f32 = 100.0;
const LINES_AROUND_INNER_PICTURE: f32 = 4.0;
const SLACK: f32 = 1.0;
const SMALLEST_SIDE: f32 = 1.0;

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
        let pixels = |name| {
            let pixels = field(name)?.as_u64()?;
            (1..=MAX_PIXELS).contains(&pixels).then_some(pixels as f32)
        };
        let percent = field(WIDTH).and_then(|width| width.as_f64());
        Some(Self {
            asset: field(ASSET)?.as_str()?.into(),
            pixels: Size {
                width: pixels(PIXEL_WIDTH)?,
                height: pixels(PIXEL_HEIGHT)?,
            },
            percent: percent
                .filter(|percent| *percent > 0.0)
                .map(|percent| (percent as f32).clamp(SMALLEST_WIDTH, FULL_WIDTH)),
        })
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
