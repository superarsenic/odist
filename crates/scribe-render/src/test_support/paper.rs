use crate::canvas::Canvas;
use crate::color::Premultiplied;
use crate::device::DeviceRectangle;
use crate::error::PaintError;
use gpui::RenderImage;
use scribe_scene::Color;
use std::sync::Arc;

pub struct Paper {
    width: i32,
    height: i32,
    pixels: Vec<Premultiplied>,
}

impl Paper {
    pub fn new(width: i32, height: i32) -> Self {
        let white = Premultiplied::from_color(Color::WHITE);
        Self {
            width,
            height,
            pixels: vec![white; (width * height) as usize],
        }
    }

    pub fn pixel(&self, x: i32, y: i32) -> [u8; 3] {
        let [blue, green, red, _] = self.pixels[(y * self.width + x) as usize].to_straight_bgra();
        [red, green, blue]
    }

    fn positions(&self) -> impl Iterator<Item = (i32, i32)> {
        let width = self.width;
        (0..self.height).flat_map(move |y| (0..width).map(move |x| (x, y)))
    }

    pub fn area_of(&self, color: [u8; 3]) -> Option<(i32, i32, i32, i32)> {
        let found: Vec<_> = self
            .positions()
            .filter(|(x, y)| self.pixel(*x, *y) == color)
            .collect();
        let left = found.iter().map(|(x, _)| *x).min()?;
        let right = found.iter().map(|(x, _)| *x).max()?;
        let top = found.iter().map(|(_, y)| *y).min()?;
        let bottom = found.iter().map(|(_, y)| *y).max()?;
        Some((left, top, right - left + 1, bottom - top + 1))
    }

    pub fn other_pixels(&self, expected: &[[u8; 3]]) -> usize {
        self.positions()
            .filter(|(x, y)| !expected.contains(&self.pixel(*x, *y)))
            .count()
    }

    fn blend(&mut self, x: i32, y: i32, color: Premultiplied) {
        if (0..self.width).contains(&x) && (0..self.height).contains(&y) {
            let pixel = &mut self.pixels[(y * self.width + x) as usize];
            *pixel = color.over(*pixel);
        }
    }

    fn cover(&mut self, area: DeviceRectangle, color_at: impl Fn(i32, i32) -> Premultiplied) {
        for y in 0..area.height {
            for x in 0..area.width {
                self.blend(area.x + x, area.y + y, color_at(x, y));
            }
        }
    }
}

impl Canvas for Paper {
    fn visible(&self) -> DeviceRectangle {
        DeviceRectangle::new(0, 0, self.width, self.height)
    }

    fn layer(&mut self, paint: impl FnOnce(&mut Self)) {
        paint(self);
    }

    fn fill(&mut self, area: DeviceRectangle, color: Color) {
        self.cover(area, |_, _| Premultiplied::from_color(color));
    }

    fn image(&mut self, area: DeviceRectangle, image: &Arc<RenderImage>) -> Result<(), PaintError> {
        let size = image.size(0);
        let (width, height) = (i32::from(size.width), i32::from(size.height));
        let bytes = image.as_bytes(0).unwrap();
        self.cover(area, |x, y| {
            let column = x * width / area.width;
            let row = y * height / area.height;
            let start = ((row * width + column) * 4) as usize;
            let [blue, green, red, alpha] = bytes[start..start + 4].try_into().unwrap();
            Premultiplied::from_rgba([red, green, blue, alpha])
        });
        Ok(())
    }
}
