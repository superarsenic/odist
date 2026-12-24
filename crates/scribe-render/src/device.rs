use scribe_scene::{Rectangle, Turn};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DevicePoint {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DeviceRectangle {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl DeviceRectangle {
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub const fn right(&self) -> i32 {
        self.x + self.width
    }

    pub const fn bottom(&self) -> i32 {
        self.y + self.height
    }

    pub const fn touches(&self, other: &Self) -> bool {
        self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeviceSpace {
    pub scale: f32,
    pub origin: DevicePoint,
}

impl DeviceSpace {
    pub fn x(&self, x: f32) -> f32 {
        x * self.scale + self.origin.x as f32
    }

    pub fn y(&self, y: f32) -> f32 {
        y * self.scale + self.origin.y as f32
    }

    pub fn snap(&self, area: Rectangle) -> Option<DeviceRectangle> {
        if !(area.width > 0.0 && area.height > 0.0) {
            return None;
        }
        let x = self.x(area.x).round() as i32;
        let y = self.y(area.y).round() as i32;
        let right = self.x(area.right()).round() as i32;
        let bottom = self.y(area.bottom()).round() as i32;
        Some(DeviceRectangle::new(
            x,
            y,
            (right - x).max(1),
            (bottom - y).max(1),
        ))
    }
}

const QUARTERS_PER_PIXEL: f32 = 4.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Quarter(u8);

impl Quarter {
    pub fn fraction(self) -> f32 {
        f32::from(self.0) / QUARTERS_PER_PIXEL
    }
}

pub fn split_into_quarters(position: f32) -> (i32, Quarter) {
    let quarters = (position * QUARTERS_PER_PIXEL).round() as i32;
    let per_pixel = QUARTERS_PER_PIXEL as i32;
    (
        quarters.div_euclid(per_pixel),
        Quarter(quarters.rem_euclid(per_pixel) as u8),
    )
}

pub fn place_glyph(x: f32, y: f32, turn: Turn) -> (DevicePoint, Quarter) {
    if turn == Turn::None {
        let (whole, quarter) = split_into_quarters(x);
        let y = y.round() as i32;
        (DevicePoint { x: whole, y }, quarter)
    } else {
        let (whole, quarter) = split_into_quarters(y);
        let x = x.round() as i32;
        (DevicePoint { x, y: whole }, quarter)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        DevicePoint, DeviceRectangle, DeviceSpace, Quarter, place_glyph, split_into_quarters,
    };
    use scribe_scene::{Rectangle, Turn};

    fn space(scale: f32) -> DeviceSpace {
        DeviceSpace {
            scale,
            origin: DevicePoint { x: 0, y: 0 },
        }
    }

    #[test]
    fn neighbouring_areas_meet_without_gap_or_overlap_at_every_scale() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let space = space(scale);
            let mut previous_right = None;
            for column in 0..40 {
                let area = Rectangle::new(column as f32 * 7.3, 0.0, 7.3, 10.0);
                let snapped = space.snap(area).unwrap();
                if let Some(right) = previous_right {
                    assert_eq!(snapped.x, right);
                }
                previous_right = Some(snapped.right());
            }
        }
    }

    #[test]
    fn a_hairline_never_disappears() {
        let line = Rectangle::new(10.2, 5.2, 100.0, 0.1);
        assert_eq!(
            space(1.0).snap(line),
            Some(DeviceRectangle::new(10, 5, 100, 1))
        );
    }

    #[test]
    fn an_area_without_extent_is_not_drawn() {
        assert_eq!(space(1.0).snap(Rectangle::new(0.0, 0.0, 0.0, 5.0)), None);
        assert_eq!(
            space(1.0).snap(Rectangle::new(0.0, 0.0, f32::NAN, 5.0)),
            None
        );
    }

    #[test]
    fn positions_round_to_quarters_also_left_of_the_window() {
        assert_eq!(split_into_quarters(3.26), (3, Quarter(1)));
        assert_eq!(split_into_quarters(3.99), (4, Quarter(0)));
        assert_eq!(split_into_quarters(-0.25), (-1, Quarter(3)));
        assert_eq!(Quarter(3).fraction(), 0.75);
    }

    #[test]
    fn only_the_reading_direction_keeps_quarters() {
        assert_eq!(
            place_glyph(1.5, 2.6, Turn::None),
            (DevicePoint { x: 1, y: 3 }, Quarter(2))
        );
        assert_eq!(
            place_glyph(1.6, 2.5, Turn::Up),
            (DevicePoint { x: 2, y: 2 }, Quarter(2))
        );
    }
}
