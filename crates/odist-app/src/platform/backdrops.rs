use gpui::{App, Global, WindowBackgroundAppearance};
use odist_workspace::WindowBackground;
use std::rc::Rc;
#[cfg(windows)]
use std::sync::OnceLock;
#[cfg(windows)]
use sysinfo::System;

#[cfg(windows)]
const FIRST_WINDOWS_WITH_TINT: u32 = 22_621;

pub trait Backdrops {
    fn offers(&self, background: WindowBackground, cx: &App) -> bool;
}

pub struct BackdropsOfSystem;

struct CurrentBackdrops(Rc<dyn Backdrops>);

impl Global for CurrentBackdrops {}

pub fn use_backdrops(backdrops: impl Backdrops + 'static, cx: &mut App) {
    cx.set_global(CurrentBackdrops(Rc::new(backdrops)));
}

pub fn backdrops(cx: &App) -> Rc<dyn Backdrops> {
    cx.try_global::<CurrentBackdrops>().map_or_else(
        || Rc::new(BackdropsOfSystem) as _,
        |current| Rc::clone(&current.0),
    )
}

#[cfg(windows)]
fn has_tint() -> bool {
    static HAS_TINT: OnceLock<bool> = OnceLock::new();
    *HAS_TINT.get_or_init(|| {
        let build = System::kernel_version().and_then(|build| build.parse::<u32>().ok());
        build.is_some_and(|build| build >= FIRST_WINDOWS_WITH_TINT)
    })
}

#[cfg(not(windows))]
const fn has_tint() -> bool {
    false
}

impl Backdrops for BackdropsOfSystem {
    fn offers(&self, background: WindowBackground, cx: &App) -> bool {
        match background {
            WindowBackground::Solid => true,
            WindowBackground::Tinted => has_tint(),
            WindowBackground::Translucent => {
                !cfg!(target_os = "linux") || cx.compositor_name() == "Wayland"
            }
        }
    }
}

pub const fn backdrop_of(background: WindowBackground) -> WindowBackgroundAppearance {
    match background {
        WindowBackground::Solid => WindowBackgroundAppearance::Opaque,
        WindowBackground::Tinted => WindowBackgroundAppearance::MicaBackdrop,
        WindowBackground::Translucent => WindowBackgroundAppearance::Blurred,
    }
}
