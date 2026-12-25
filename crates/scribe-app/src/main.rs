#![forbid(unsafe_code)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use scribe_app::files::Computer;
use scribe_app::platform::FoldersOfThisComputer;
use scribe_app::{start, window};
use scribe_text::{FontSources, Fonts};
use std::path::PathBuf;
use std::sync::Arc;

fn main() {
    let wanted = std::env::args_os().nth(1).map(PathBuf::from);
    start::run(gpui_platform::application(), move |cx| {
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let Some(folders) = FoldersOfThisComputer::find() else {
            eprintln!("scribe could not find the user's folders");
            return cx.quit();
        };
        let fonts = Fonts::new(FontSources::BundledAndSystem);
        let computer = Arc::new(Computer::new(folders));
        let opening = window::open(computer, fonts, wanted, cx);
        cx.spawn(async move |cx| {
            if let Err(error) = opening.await {
                eprintln!("The window could not be opened: {error}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
}
