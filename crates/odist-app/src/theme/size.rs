use gpui::{App, Global, Pixels, WindowId};
use std::cell::Cell;
use std::collections::HashMap;

const COMPACT_ROW: f32 = 0.82;
const COMPACT_SPACE: f32 = 0.7;
const LOWEST_ROW: f32 = 24.0;

thread_local! {
    static SCALE: Cell<f32> = const { Cell::new(1.0) };
    static IS_COMPACT: Cell<bool> = const { Cell::new(false) };
}

#[derive(Default)]
pub struct WindowScales(HashMap<WindowId, f32>);

impl Global for WindowScales {}

impl WindowScales {
    pub fn keep(window: WindowId, fits: f32, cx: &mut App) -> f32 {
        let known = cx.try_global::<Self>();
        if known.and_then(|scales| scales.0.get(&window)) != Some(&fits) {
            cx.default_global::<Self>().0.insert(window, fits);
        }
        let scales = cx.global::<Self>().0.values().copied();
        scales.fold(fits, f32::min)
    }

    pub fn forget(window: WindowId, cx: &mut App) {
        if cx.has_global::<Self>() {
            cx.global_mut::<Self>().0.remove(&window);
        }
    }
}

pub fn scale() -> f32 {
    SCALE.get()
}

pub fn set_scale(scale: f32) -> bool {
    SCALE.replace(scale) != scale
}

pub fn set_compact(is_compact: bool) -> bool {
    IS_COMPACT.replace(is_compact) != is_compact
}

pub fn row_height(height: f32) -> f32 {
    if IS_COMPACT.get() {
        (height * COMPACT_ROW).round().max(LOWEST_ROW.min(height))
    } else {
        height
    }
}

pub fn space(length: f32) -> Pixels {
    px(if IS_COMPACT.get() {
        (length * COMPACT_SPACE).round()
    } else {
        length
    })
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
    fn compact_rows_stay_high_enough_to_be_clicked() {
        assert_eq!((row_height(34.0), space(10.0)), (34.0, px(10.0)));
        assert!(set_compact(true));
        for height in 20..=60u8 {
            let height = f32::from(height);
            assert!(row_height(height) <= height);
            assert!(row_height(height) >= height.min(LOWEST_ROW));
        }
        assert!(row_height(34.0) < 34.0 && space(10.0) < px(10.0));
        set_compact(false);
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
