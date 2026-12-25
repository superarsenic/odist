use super::computer::Computer;
use scribe_workspace::{ComputerSettings, PreferencesNotice};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

const LONGEST_WAIT_FOR_READERS: Duration = Duration::from_secs(10);
const PAUSE: Duration = Duration::from_millis(5);

pub fn open(
    computer: &Computer,
    changed: impl Fn() + Send + Sync + 'static,
) -> (Arc<ComputerSettings>, Option<PreferencesNotice>) {
    let data = computer.folders.data();
    let (settings, notice) = ComputerSettings::open(&data, &computer.work_folder(), changed);
    (Arc::new(settings), notice)
}

pub fn close(mut settings: Arc<ComputerSettings>) {
    settings.start_closing();
    let start = Instant::now();
    loop {
        settings = match Arc::try_unwrap(settings) {
            Ok(settings) => {
                if let Err(error) = settings.close() {
                    eprintln!("The preferences are not in their file yet: {error}");
                }
                return;
            }
            Err(still_read) => still_read,
        };
        if start.elapsed() > LONGEST_WAIT_FOR_READERS {
            return;
        }
        thread::sleep(PAUSE);
    }
}
