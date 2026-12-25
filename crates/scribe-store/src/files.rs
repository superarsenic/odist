use scribe_core::Id;
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const ATTEMPTS: u32 = 5;
const PAUSE: Duration = Duration::from_millis(40);
const READ_SIZE: usize = 256 * 1024;
const DRAFT_SUFFIX: &str = ".draft";
const SECONDS_OF_A_DAY: u64 = 86_400;

pub(crate) type Fingerprint = String;

#[cfg(test)]
pub(crate) mod interruption {
    use std::cell::Cell;
    use std::io;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    #[derive(Clone, Copy)]
    pub(crate) enum Effect {
        Failure,
        ProcessEnd(i32),
    }

    static CLOSED_GATE: Mutex<Option<PathBuf>> = Mutex::new(None);

    pub(crate) fn close_gate(folder: Option<&Path>) {
        *CLOSED_GATE.lock().unwrap() = folder.map(Path::to_owned);
    }

    pub(super) fn wait_at_gate(target: &Path) {
        let is_closed = || {
            let gate = CLOSED_GATE.lock().unwrap();
            gate.as_ref().is_some_and(|gate| target.starts_with(gate))
        };
        while is_closed() {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    thread_local! {
        static PLANNED: Cell<Option<(usize, Effect)>> = const { Cell::new(None) };
    }

    pub(crate) fn plan(steps_before: usize, effect: Effect) {
        PLANNED.set(Some((steps_before, effect)));
    }

    pub(crate) fn was_reached() -> bool {
        PLANNED.take().is_none()
    }

    pub(super) fn step() -> io::Result<()> {
        match PLANNED.get() {
            None => Ok(()),
            Some((0, Effect::Failure)) => {
                PLANNED.set(None);
                Err(io::Error::other("interrupted by a test"))
            }
            Some((0, Effect::ProcessEnd(code))) => std::process::exit(code),
            Some((steps, effect)) => {
                PLANNED.set(Some((steps - 1, effect)));
                Ok(())
            }
        }
    }
}

#[cfg(test)]
use interruption::step;

#[cfg(not(test))]
fn step() -> io::Result<()> {
    Ok(())
}

pub(crate) fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(suffix);
    name.into()
}

pub(crate) fn draft_beside(path: &Path) -> PathBuf {
    with_suffix(path, &format!(".{}.tmp", Id::generate()))
}

pub(crate) fn free_name(path: &Path, reason: &str) -> PathBuf {
    free_name_among(reason, |note| with_suffix(path, note))
}

pub(crate) fn free_name_of_kind(path: &Path, reason: &str) -> PathBuf {
    let extension = path.extension().map(|extension| {
        let mut suffix = OsString::from(".");
        suffix.push(extension);
        suffix
    });
    free_name_among(reason, |note| {
        let mut name = with_suffix(&path.with_extension(""), note).into_os_string();
        name.push(extension.as_deref().unwrap_or_default());
        name.into()
    })
}

fn free_name_among(reason: &str, name_with: impl Fn(&str) -> PathBuf) -> PathBuf {
    let date = date_of(SystemTime::now());
    let mut number = 1;
    loop {
        let count = match number {
            1 => String::new(),
            number => format!(" {number}"),
        };
        let name = name_with(&format!(" ({reason} {date}{count})"));
        let is_free = |name: &Path| name.symlink_metadata().is_err();
        if is_free(&name) && is_free(&crate::sidecars::journal_of(&name)) {
            return name;
        }
        number += 1;
    }
}

fn date_of(time: SystemTime) -> String {
    let passed = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    let days = passed.as_secs() / SECONDS_OF_A_DAY + 719_468;
    let era = days / 146_097;
    let day_of_era = days % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = (shifted_month + 2) % 12 + 1;
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

pub(crate) fn if_present<T>(result: io::Result<T>) -> io::Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

pub(crate) fn remove(path: &Path) -> io::Result<()> {
    step()?;
    if_present(fs::remove_file(path)).map(|_| ())
}

pub(crate) fn rename(from: &Path, to: &Path) -> io::Result<()> {
    step()?;
    let mut renamed = fs::rename(from, to);
    for _ in 1..ATTEMPTS {
        if !matches!(&renamed, Err(error) if error.kind() != ErrorKind::NotFound) {
            break;
        }
        std::thread::sleep(PAUSE);
        renamed = fs::rename(from, to);
    }
    renamed?;
    flush_folder_of(to)
}

#[cfg(unix)]
fn flush_folder_of(path: &Path) -> io::Result<()> {
    path.parent()
        .map_or(Ok(()), |folder| File::open(folder)?.sync_all())
}

#[cfg(not(unix))]
fn flush_folder_of(_: &Path) -> io::Result<()> {
    Ok(())
}

fn hash_all(path: &Path, mut pass_on: impl FnMut(&[u8]) -> io::Result<()>) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut buffer = vec![0; READ_SIZE];
    let mut hash = Sha256::new();
    loop {
        let count = file.read(&mut buffer)?;
        let Some(read) = buffer.get(..count).filter(|read| !read.is_empty()) else {
            break;
        };
        hash.update(read);
        pass_on(read)?;
    }
    let digest = hash.finalize();
    Ok(digest.iter().map(|byte| format!("{byte:02x}")).collect())
}

pub(crate) fn fingerprint(path: &Path) -> io::Result<Fingerprint> {
    step()?;
    hash_all(path, |_| Ok(()))
}

pub(crate) fn copy(from: &Path, to: &Path) -> io::Result<Fingerprint> {
    step()?;
    #[cfg(test)]
    interruption::wait_at_gate(to);
    let mut target = File::create(to)?;
    let copied = hash_all(from, |bytes| target.write_all(bytes))?;
    step()?;
    target.sync_all()?;
    Ok(copied)
}

pub(crate) fn write_durably(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let draft = with_suffix(path, DRAFT_SUFFIX);
    write_and_sync(&draft, bytes)?;
    rename(&draft, path)
}

pub(crate) fn write_and_sync(path: &Path, bytes: &[u8]) -> io::Result<()> {
    step()?;
    let mut file = File::create(path)?;
    file.write_all(bytes)?;
    step()?;
    file.sync_all()
}

pub(crate) enum Reserved {
    New,
    Empty,
}

pub(crate) fn reserve(path: &Path) -> io::Result<Reserved> {
    step()?;
    match File::create_new(path) {
        Ok(_) => Ok(Reserved::New),
        Err(error) => {
            let is_empty = |file: fs::Metadata| file.is_file() && file.len() == 0;
            let is_empty = path.metadata().is_ok_and(is_empty);
            is_empty.then_some(Reserved::Empty).ok_or(error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::date_of;
    use std::time::{Duration, UNIX_EPOCH};

    #[test]
    fn dates_follow_the_calendar() {
        for (days, date) in [
            (0, "1970-01-01"),
            (59, "1970-03-01"),
            (11_016, "2000-02-29"),
            (11_017, "2000-03-01"),
            (20_811, "2026-12-24"),
            (20_818, "2026-12-31"),
            (47_540, "2100-02-28"),
            (47_541, "2100-03-01"),
        ] {
            let time = UNIX_EPOCH + Duration::from_secs(days * 86_400 + 86_399);
            assert_eq!(date_of(time), date);
        }
    }
}
