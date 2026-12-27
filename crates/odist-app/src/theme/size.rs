use gpui::Pixels;
use std::cell::Cell;

thread_local! {
    static SCALE: Cell<f32> = const { Cell::new(1.0) };
}

pub fn scale() -> f32 {
    SCALE.get()
}

pub fn set_scale(scale: f32) -> bool {
    SCALE.replace(scale) != scale
}

pub fn px(length: f32) -> Pixels {
    gpui::px(on_screen(length))
}

pub fn on_screen(length: f32) -> f32 {
    length * scale()
}

pub fn in_units(length: Pixels) -> f32 {
    f32::from(length) / scale()
}

pub fn fitting(wanted: f32, room: [f32; 2], least: [f32; 2]) -> f32 {
    let fits = (room[0] / least[0]).min(room[1] / least[1]);
    wanted.min(fits.max(1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_grow_and_are_read_back() {
        assert!(set_scale(1.5));
        assert!(!set_scale(1.5));
        assert_eq!(px(10.0), gpui::px(15.0));
        assert_eq!(in_units(px(10.0)), 10.0);
        set_scale(1.0);
    }

    #[test]
    fn a_small_window_limits_only_enlarging() {
        let least = [640.0, 320.0];
        assert_eq!(fitting(2.0, [1920.0, 1080.0], least), 2.0);
        assert_eq!(fitting(2.0, [960.0, 1080.0], least), 1.5);
        assert_eq!(fitting(2.0, [1920.0, 400.0], least), 1.25);
        assert_eq!(fitting(2.0, [600.0, 300.0], least), 1.0);
        assert_eq!(fitting(0.9, [600.0, 300.0], least), 0.9);
    }
}
