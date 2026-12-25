use crate::assets::Assets;
use crate::borders;
use crate::keys;
use crate::platform::{SystemClipboard, use_clipboard};
use crate::theme::Theme;
use crate::window;
use gpui::{App, Application, Result, Window};
use std::borrow::Cow;

pub const FALLBACK_FONT: &str = "Noto Sans";

const FALLBACK_FONT_FILES: [&[u8]; 2] = [
    include_bytes!("../assets/fonts/NotoSans-Regular.ttf"),
    include_bytes!("../assets/fonts/NotoSans-Bold.ttf"),
];

pub fn run(application: Application, open: impl FnOnce(&mut App) + 'static) {
    application.with_assets(Assets).run(|cx| match prepare(cx) {
        Ok(()) => {
            use_clipboard(SystemClipboard, cx);
            open(cx);
        }
        Err(error) => {
            eprintln!("scribe could not start: {error}");
            cx.quit();
        }
    });
}

pub fn prepare(cx: &mut App) -> Result<()> {
    let files = FALLBACK_FONT_FILES.map(Cow::Borrowed);
    cx.text_system().add_fonts(files.into())?;
    gpui_component::init(cx);
    Theme::chosen(None, cx).apply(cx);
    keys::prepare(cx);
    borders::bind_keys(cx)?;
    window::bind_keys(cx);
    Ok(())
}

pub fn after_first_frame(window: &Window, act: impl FnOnce(&mut App) + 'static) {
    window.on_next_frame(|window, _| window.on_next_frame(|_, cx| act(cx)));
}
