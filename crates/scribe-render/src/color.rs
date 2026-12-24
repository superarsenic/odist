use scribe_scene::Color;

const LARGEST_CHANNEL: f32 = 255.0;

pub fn channel(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * LARGEST_CHANNEL).round() as u8
}

pub fn unit(value: u8) -> f32 {
    f32::from(value) / LARGEST_CHANNEL
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Premultiplied([f32; 4]);

impl Premultiplied {
    pub fn from_color(color: Color) -> Self {
        Self([
            color.red * color.alpha,
            color.green * color.alpha,
            color.blue * color.alpha,
            color.alpha,
        ])
    }

    pub fn from_rgba([red, green, blue, alpha]: [u8; 4]) -> Self {
        Self::from_color(Color::rgb(red, green, blue).with_alpha(unit(alpha)))
    }

    pub const fn from_parts(parts: [f32; 4]) -> Self {
        Self(parts)
    }

    pub const fn parts(self) -> [f32; 4] {
        self.0
    }

    #[must_use]
    pub fn faded(self, factor: f32) -> Self {
        Self(self.0.map(|part| part * factor))
    }

    #[must_use]
    pub fn over(self, below: Self) -> Self {
        let remaining = 1.0 - self.0[3];
        Self(std::array::from_fn(|part| {
            self.0[part] + below.0[part] * remaining
        }))
    }

    pub fn to_straight_bgra(self) -> [u8; 4] {
        let [red, green, blue, alpha] = self.0;
        if alpha <= 0.0 {
            return [0; 4];
        }
        [
            channel(blue / alpha),
            channel(green / alpha),
            channel(red / alpha),
            channel(alpha),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::Premultiplied;
    use scribe_scene::Color;

    #[test]
    fn half_transparent_pixels_keep_their_full_colour() {
        let orange = Color::rgb(255, 128, 0).with_alpha(0.5);
        assert_eq!(
            Premultiplied::from_color(orange).to_straight_bgra(),
            [0, 128, 255, 128]
        );
    }

    #[test]
    fn a_covered_colour_does_not_shine_through() {
        let red = Premultiplied::from_color(Color::rgb(255, 0, 0));
        let blue = Premultiplied::from_color(Color::rgb(0, 0, 255));
        assert_eq!(blue.over(red), blue);
        assert_eq!(
            blue.faded(0.5).over(red).to_straight_bgra(),
            [128, 0, 128, 255]
        );
    }
}
