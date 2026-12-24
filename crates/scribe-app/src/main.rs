#![forbid(unsafe_code)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use gpui::TaskExt;
use scribe_app::{start, trial};

fn main() {
    start::run(
        gpui_platform::application(),
        |cx| match trial::sample_chapter() {
            Ok(chapter) => trial::open(chapter, cx).detach_and_log_err(cx),
            Err(error) => {
                eprintln!("The sample chapter is broken: {error}");
                cx.quit();
            }
        },
    );
}
