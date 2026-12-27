use super::sample_table::{Place, SampleTable};
use crate::borders::{BorderLine, LineKind};
use crate::theme::Theme;
use gpui::{
    App, Bounds, Entity, Hsla, IntoElement, Pixels, Styled, Window, canvas, point, px, rgb, size,
};

const WIDTH: f32 = 264.0;
const HEIGHT: f32 = 160.0;
const POINT: f32 = 4.0 / 3.0;
const DASHES: f32 = 3.0;

pub fn table_drawing(table: Entity<SampleTable>, cx: &App) -> impl IntoElement + use<> {
    let ink = Theme::of(cx).text;
    canvas(
        |_, _, _| (),
        move |bounds, (), window, cx| paint(table.read(cx), bounds, ink, window),
    )
    .w(px(WIDTH))
    .h(px(HEIGHT))
}

fn paint(table: &SampleTable, bounds: Bounds<Pixels>, ink: Hsla, window: &mut Window) {
    let cell = size(WIDTH / table.columns as f32, HEIGHT / table.rows as f32);
    for (place, _) in table.places() {
        let line = table.line(place);
        let (row, column, is_horizontal) = match place {
            Place::Above { row, column } => (row, column, true),
            Place::Before { row, column } => (row, column, false),
        };
        let start = point(column as f32 * cell.width, row as f32 * cell.height);
        let length = if is_horizontal {
            cell.width
        } else {
            cell.height
        };
        for (along, across, extent, thickness) in pieces(line, length) {
            let (offset, area) = if is_horizontal {
                (point(along, across), size(extent, thickness))
            } else {
                (point(across, along), size(thickness, extent))
            };
            let corner = bounds.origin + point(px(start.x + offset.x), px(start.y + offset.y));
            let color = line.color.map_or(ink, |color| rgb(color.0).into());
            window.paint_quad(gpui::fill(
                Bounds::new(corner, size(px(area.width), px(area.height))),
                color,
            ));
        }
    }
}

fn pieces(line: BorderLine, length: f32) -> Vec<(f32, f32, f32, f32)> {
    let width = (line.width as f32 * POINT).max(1.0);
    let half = width / 2.0;
    let dashes = |dash: f32| {
        let count = (length / (2.0 * dash)).floor() as usize;
        (0..count)
            .map(|index| (index as f32 * 2.0 * dash, -half, dash, width))
            .collect()
    };
    match line.kind {
        LineKind::NoLine => Vec::new(),
        LineKind::Solid => vec![(-half, -half, length + width, width)],
        LineKind::Dashed => dashes(width * DASHES),
        LineKind::Dotted => dashes(width),
        LineKind::Double => vec![
            (0.0, -half, length, width / 3.0),
            (0.0, half - width / 3.0, length, width / 3.0),
        ],
    }
}
