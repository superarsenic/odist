use crate::print_colors::{TEXT_COLORS, printed_background};
use odist_core::style::{BorderLine, BoxEdge, BoxLook, LineStyle};
use odist_core::{
    BlockPicture, CellPadding, ColorChoice, Node, Picture, Rgb, TextPicture, attribute,
};

const POINTS_PER_PIXEL: f64 = 0.75;
const LINES_BESIDE_PICTURE: f64 = 3.0;
const FULL_WIDTH: f64 = 100.0;
const FULL_HEIGHT: f64 = 100.0;
const MIDDLE_OF_TEXT: f64 = 0.35;
const INDENT_PER_LEVEL: f64 = 2.0;
const ROOM_FOR_LABEL: f64 = 1.75;
const THICK_EDGE: f64 = 3.0;
const THIN_EDGE: f64 = 1.0;
pub const BOX_PADDING: CellPadding = CellPadding {
    top: 8.0,
    right: 12.0,
    bottom: 8.0,
    left: 12.0,
};
pub const BLACK: Rgb = Rgb {
    red: 0,
    green: 0,
    blue: 0,
};

pub fn inside_box(width: f64) -> f64 {
    (width - BOX_PADDING.left - BOX_PADDING.right).max(1.0)
}

pub fn picture_size(
    shown: &BlockPicture,
    [room_width, room_height]: [f64; 2],
    body_size: f64,
) -> [f64; 2] {
    let Picture {
        pixel_width,
        pixel_height,
        ..
    } = shown.picture;
    let [width, height] =
        [pixel_width, pixel_height].map(|pixels| f64::from(pixels) * POINTS_PER_PIXEL);
    let wanted = match shown.width_percent {
        Some(percent) => room_width * f64::from(percent) / FULL_WIDTH,
        None => width.min(room_width),
    };
    let tallest = (room_height - body_size * LINES_BESIDE_PICTURE).max(body_size);
    let width_shown = wanted.min(tallest * width / height).max(1.0);
    [width_shown, (width_shown * height / width).max(1.0)]
}

pub fn text_picture_size(
    shown: &TextPicture,
    font_size: f64,
    room: f64,
) -> ([f64; 2], Option<f64>) {
    let shape = f64::from(shown.picture.pixel_width) / f64::from(shown.picture.pixel_height);
    let height = (font_size * f64::from(shown.height_percent) / FULL_HEIGHT)
        .min(room / shape)
        .max(1.0);
    let lowered = shown
        .is_centered
        .then_some(height / 2.0 - font_size * MIDDLE_OF_TEXT);
    ([(height * shape).max(1.0), height], lowered)
}

pub fn box_shading(node: &Node, look: &BoxLook) -> Option<Rgb> {
    let own = node.attributes.get(attribute::CALLOUT_COLOR);
    let own = own.and_then(|value| ColorChoice::from_text(value.as_str()?));
    look.background
        .map(|color| printed_background(color, own.is_some()))
}

pub fn box_borders(look: &BoxLook) -> [BorderLine; 4] {
    let line = |width| BorderLine {
        style: LineStyle::Solid,
        width,
        color: Some(
            look.edge_color
                .map_or(BLACK, |color| TEXT_COLORS.printed(color)),
        ),
    };
    let (thick, none) = (line(THICK_EDGE), BorderLine::NONE);
    match look.edge {
        BoxEdge::None => [none; 4],
        BoxEdge::Start => [none, thick, none, none],
        BoxEdge::Sides => [none, thick, none, thick],
        BoxEdge::Box => [line(THIN_EDGE); 4],
    }
}

pub fn list_indent(level: u8, body_size: f64) -> f64 {
    f64::from(level + 1) * INDENT_PER_LEVEL * body_size
}

pub fn label_indent(body_size: f64) -> f64 {
    -ROOM_FOR_LABEL * body_size
}

pub fn picture_extension(media_type: &str) -> Option<&'static str> {
    match media_type {
        "image/png" => Some("png"),
        "image/jpeg" => Some("jpeg"),
        "image/gif" => Some("gif"),
        _ => None,
    }
}
