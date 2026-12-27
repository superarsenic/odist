#![forbid(unsafe_code)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use sanat_app::files::Computer;
use sanat_app::platform::FoldersOfThisComputer;
use sanat_app::updates::{UpdatesOfThisProgram, use_updates};
use sanat_app::{start, window};
use sanat_text::{FontSources, Fonts};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

fn main() -> ExitCode {
    let wanted = std::env::args_os().nth(1).map(PathBuf::from);
    start::run(gpui_platform::application(), move |cx| {
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let Some(folders) = FoldersOfThisComputer::find() else {
            return start::give_up("Sanat could not find the user's folders", cx);
        };
        if let Ok(updates) = UpdatesOfThisProgram::find() {
            use_updates(updates, cx);
        }
        let fonts = Fonts::new(FontSources::BundledAndSystem);
        let computer = Arc::new(Computer::new(folders));
        let opening = window::open(computer, fonts, wanted, cx);
        cx.spawn(async move |cx| {
            if let Err(error) = opening.await {
                let problem = format!("The window could not be opened: {error}");
                cx.update(|cx| start::give_up(problem, cx));
            }
        })
        .detach();
    })
}
