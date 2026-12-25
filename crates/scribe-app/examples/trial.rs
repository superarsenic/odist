use gpui::TaskExt;
use scribe_app::{start, trial};
use std::process::ExitCode;

fn main() -> ExitCode {
    start::run(
        gpui_platform::application(),
        |cx| match trial::sample_chapter() {
            Ok(chapter) => trial::open(chapter, cx).detach_and_log_err(cx),
            Err(error) => start::give_up(format!("The sample chapter is broken: {error}"), cx),
        },
    )
}
