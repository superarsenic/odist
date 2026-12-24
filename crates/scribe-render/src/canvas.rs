use crate::device::DeviceRectangle;
use crate::error::PaintError;
use gpui::{Bounds, Corners, Pixels, RenderImage, Rgba, Window, fill, point, px, size};
use scribe_scene::Color;
use std::sync::Arc;

pub trait Canvas {
    fn visible(&self) -> DeviceRectangle;
    fn layer(&mut self, paint: impl FnOnce(&mut Self));
    fn fill(&mut self, area: DeviceRectangle, color: Color);
    fn image(&mut self, area: DeviceRectangle, image: &Arc<RenderImage>) -> Result<(), PaintError>;
}

impl Canvas for Window {
    fn visible(&self) -> DeviceRectangle {
        let bounds = self.content_mask().bounds;
        let device = |value: Pixels| f32::from(value) * self.scale_factor();
        let x = device(bounds.left()).floor() as i32;
        let y = device(bounds.top()).floor() as i32;
        let right = device(bounds.right()).ceil() as i32;
        let bottom = device(bounds.bottom()).ceil() as i32;
        DeviceRectangle::new(x, y, right - x, bottom - y)
    }

    fn layer(&mut self, paint: impl FnOnce(&mut Self)) {
        self.paint_layer(paint);
    }

    fn fill(&mut self, area: DeviceRectangle, color: Color) {
        let bounds = to_logical(area, self.scale_factor());
        self.paint_quad(fill(bounds, to_gpui(color)));
    }

    fn image(&mut self, area: DeviceRectangle, image: &Arc<RenderImage>) -> Result<(), PaintError> {
        let bounds = to_logical(area, self.scale_factor());
        self.paint_image(bounds, bounds, Corners::default(), image.clone(), 0, false)
            .map_err(|error| PaintError::ImageRejected(error.into()))
    }
}

fn to_logical(area: DeviceRectangle, scale: f32) -> Bounds<Pixels> {
    let pixels = |value: i32| px(value as f32 / scale);
    Bounds::new(
        point(pixels(area.x), pixels(area.y)),
        size(pixels(area.width), pixels(area.height)),
    )
}

fn to_gpui(color: Color) -> Rgba {
    Rgba {
        r: color.red,
        g: color.green,
        b: color.blue,
        a: color.alpha,
    }
}
