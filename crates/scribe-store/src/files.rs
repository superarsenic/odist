use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

const ATTEMPTS: u32 = 5;
const PAUSE: Duration = Duration::from_millis(40);

pub(crate) fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(suffix);
    name.into()
}

pub(crate) fn replace(from: &Path, to: &Path) -> io::Result<()> {
    let mut replaced = fs::rename(from, to);
    for _ in 1..ATTEMPTS {
        if replaced.is_ok() {
            break;
        }
        std::thread::sleep(PAUSE);
        replaced = fs::rename(from, to);
    }
    replaced?;
    flush_folder_of(to)
}

#[cfg(unix)]
fn flush_folder_of(path: &Path) -> io::Result<()> {
    path.parent()
        .map_or(Ok(()), |folder| fs::File::open(folder)?.sync_all())
}

#[cfg(not(unix))]
fn flush_folder_of(_: &Path) -> io::Result<()> {
    Ok(())
}
