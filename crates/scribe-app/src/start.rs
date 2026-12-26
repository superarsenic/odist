use crate::assets::Assets;
use crate::borders;
use crate::keys;
use crate::platform::{SystemClipboard, use_clipboard};
use crate::theme::Theme;
use crate::window;
use gpui::{App, Application, Global, Result, Window};
use scribe_text::BUNDLED_SERIF_FILES;
use std::borrow::Cow;
use std::cell::Cell;
use std::fmt::Display;
use std::process::ExitCode;
use std::rc::Rc;

pub const FALLBACK_FONT: &str = "Noto Sans";

const FALLBACK_FONT_FILES: [&[u8]; 2] = [
    include_bytes!("../assets/fonts/NotoSans-Regular.ttf"),
    include_bytes!("../assets/fonts/NotoSans-Bold.ttf"),
];

const COMPOSITOR_WITHOUT_DESKTOP: &str = "headless";

#[derive(Clone, Default)]
struct HasGivenUp(Rc<Cell<bool>>);

impl Global for HasGivenUp {}

pub fn run(application: Application, open: impl FnOnce(&mut App) + 'static) -> ExitCode {
    let has_given_up = HasGivenUp::default();
    let seen_by_app = has_given_up.clone();
    application.with_assets(Assets).run(|cx| {
        cx.set_global(seen_by_app);
        if cx.compositor_name() == COMPOSITOR_WITHOUT_DESKTOP {
            let problem = "scribe needs a graphical desktop, \
                           but neither WAYLAND_DISPLAY nor DISPLAY names one";
            return give_up(problem, cx);
        }
        match prepare(cx) {
            Ok(()) => {
                use_clipboard(SystemClipboard::default(), cx);
                open(cx);
            }
            Err(error) => give_up(format!("scribe could not start: {error}"), cx),
        }
    });
    if has_given_up.0.get() {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

pub fn give_up(problem: impl Display, cx: &mut App) {
    eprintln!("{problem}");
    cx.default_global::<HasGivenUp>().0.set(true);
    quit_once_running(cx);
}

fn quit_once_running(cx: &App) {
    cx.spawn(async |cx| cx.update(|cx| cx.quit())).detach();
}

pub fn prepare(cx: &mut App) -> Result<()> {
    let files = FALLBACK_FONT_FILES.into_iter().chain(BUNDLED_SERIF_FILES);
    let files = files.map(Cow::Borrowed).collect();
    cx.text_system().add_fonts(files)?;
    gpui_component::init(cx);
    Theme::chosen(None, cx).apply(cx);
    keys::prepare(cx);
    borders::bind_keys(cx)?;
    window::bind_keys(cx)?;
    Ok(())
}

pub fn after_first_frame(window: &Window, act: impl FnOnce(&mut App) + 'static) {
    window.on_next_frame(|window, _| window.on_next_frame(|_, cx| act(cx)));
}
