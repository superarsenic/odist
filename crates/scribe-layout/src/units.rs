pub const LAYOUT_UNITS_PER_INCH: f64 = 96.0;
const POINTS_PER_INCH: f64 = 72.0;

pub fn layout_units(points: f64) -> f32 {
    (points / POINTS_PER_INCH * LAYOUT_UNITS_PER_INCH) as f32
}

pub(crate) fn points(units: f64) -> f64 {
    units / LAYOUT_UNITS_PER_INCH * POINTS_PER_INCH
}
