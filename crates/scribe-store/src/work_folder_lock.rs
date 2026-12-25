use crate::StoreError;
use crate::files::if_present;
use scribe_core::Id;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const TURN_SUFFIX: &str = ".turn";
const LONGEST_WAIT: Duration = Duration::from_secs(10);
const PAUSE: Duration = Duration::from_millis(20);

pub(crate) struct WorkFolderLock {
    _file: File,
}

struct Turn<'a> {
    folder: &'a Path,
    lock_name: &'a str,
    name: String,
    _file: File,
}

fn to_lock() -> OpenOptions {
    let mut options = File::options();
    options.create(true).truncate(false).write(true);
    options
}

fn try_lock(file: &File) -> io::Result<bool> {
    match file.try_lock() {
        Ok(()) => Ok(true),
        Err(TryLockError::WouldBlock) => Ok(false),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

fn is_waiting(turn: &Path) -> io::Result<bool> {
    let Some(file) = if_present(File::options().write(true).open(turn))? else {
        return Ok(false);
    };
    let is_left_behind = try_lock(&file)?;
    if is_left_behind {
        fs::remove_file(turn).ok();
    }
    Ok(!is_left_behind)
}

impl<'a> Turn<'a> {
    fn new(folder: &'a Path, lock_name: &'a str) -> io::Result<Self> {
        loop {
            let name = format!("{lock_name}.{}{TURN_SUFFIX}", Id::generate());
            let path = folder.join(&name);
            let file = to_lock().open(&path)?;
            if try_lock(&file)? && path.exists() {
                return Ok(Self {
                    folder,
                    lock_name,
                    name,
                    _file: file,
                });
            }
        }
    }

    fn has_come(&self) -> io::Result<bool> {
        let mut earlier: Vec<PathBuf> = Vec::new();
        for entry in fs::read_dir(self.folder)? {
            let entry = entry?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let is_turn = name.ends_with(TURN_SUFFIX) && name.starts_with(self.lock_name);
            if is_turn && *name < *self.name {
                earlier.push(entry.path());
            }
        }
        let is_anyone_waiting = earlier.iter().any(|turn| is_waiting(turn).unwrap_or(false));
        Ok(!is_anyone_waiting)
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        fs::remove_file(self.folder.join(&self.name)).ok();
    }
}

impl WorkFolderLock {
    pub(crate) fn if_free(folder: &Path, name: &str) -> Result<Option<Self>, StoreError> {
        fs::create_dir_all(folder)?;
        let file = to_lock().open(folder.join(name))?;
        let turn = Turn::new(folder, name)?;
        let is_taken = turn.has_come()? && try_lock(&file)?;
        Ok(is_taken.then_some(Self { _file: file }))
    }

    pub(crate) fn named(folder: &Path, name: &str) -> Result<Self, StoreError> {
        fs::create_dir_all(folder)?;
        let end = Instant::now() + LONGEST_WAIT;
        let file = to_lock().open(folder.join(name))?;
        let turn = Turn::new(folder, name)?;
        while !(turn.has_come()? && try_lock(&file)?) {
            if Instant::now() >= end {
                return Err(StoreError::InUse);
            }
            std::thread::sleep(PAUSE);
        }
        Ok(Self { _file: file })
    }
}

#[cfg(test)]
mod tests {
    use super::{LONGEST_WAIT, TURN_SUFFIX, WorkFolderLock};
    use crate::StoreError;
    use crate::faults::Folder;
    use std::sync::Barrier;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    const NAME: &str = "a.lock";
    const TURNS: usize = 30;
    const EAGER: usize = 3;

    #[test]
    fn whoever_waits_is_not_overtaken_for_ever() {
        let folder = Folder::new();
        let (taken, is_done) = (AtomicUsize::new(0), AtomicBool::new(false));
        let take = || {
            let lock = WorkFolderLock::named(&folder.0, NAME).unwrap();
            taken.fetch_add(1, Ordering::Relaxed);
            lock
        };
        let start = Barrier::new(EAGER + 1);
        let mut overtaken = Vec::new();
        std::thread::scope(|scope| {
            for _ in 0..EAGER {
                scope.spawn(|| {
                    start.wait();
                    while !is_done.load(Ordering::Relaxed) {
                        let _lock = take();
                        std::thread::sleep(Duration::from_millis(1));
                    }
                });
            }
            start.wait();
            std::thread::sleep(Duration::from_millis(20));
            for _ in 0..TURNS {
                let before = taken.load(Ordering::Relaxed);
                drop(take());
                overtaken.push(taken.load(Ordering::Relaxed) - before);
            }
            is_done.store(true, Ordering::Relaxed);
        });
        assert!(taken.into_inner() >= 2 * TURNS, "nobody else took it");
        let most = 2 * EAGER + 1;
        assert!(
            overtaken.iter().all(|turns| *turns <= most),
            "{overtaken:?}"
        );
    }

    #[test]
    fn a_taken_lock_is_not_waited_for_if_only_a_free_one_is_wanted() {
        let folder = Folder::new();
        let held = WorkFolderLock::if_free(&folder.0, NAME).unwrap();
        assert!(held.is_some());
        let start = Instant::now();
        let refused = WorkFolderLock::if_free(&folder.0, NAME).unwrap();
        assert!(refused.is_none() && start.elapsed() < LONGEST_WAIT / 2);
        assert!(
            WorkFolderLock::if_free(&folder.0, "b.lock")
                .unwrap()
                .is_some()
        );
        drop(held);
        assert!(WorkFolderLock::if_free(&folder.0, NAME).unwrap().is_some());
    }

    #[test]
    fn a_turn_left_by_a_crash_does_not_hold_anyone_up() {
        let folder = Folder::new();
        let left = folder.file(&format!("{NAME}.0{TURN_SUFFIX}"));
        std::fs::write(&left, "").unwrap();
        let start = Instant::now();
        drop(WorkFolderLock::named(&folder.0, NAME).unwrap());
        assert!(start.elapsed() < LONGEST_WAIT);
        assert_eq!(std::fs::read_dir(&folder.0).unwrap().count(), 1);
        assert!(!left.exists());
    }

    #[test]
    fn a_lock_that_stays_taken_is_given_up_and_the_turn_with_it() {
        let folder = Folder::new();
        let held = WorkFolderLock::named(&folder.0, NAME).unwrap();
        let refused = WorkFolderLock::named(&folder.0, NAME).err();
        assert_eq!(refused, Some(StoreError::InUse));
        assert_eq!(std::fs::read_dir(&folder.0).unwrap().count(), 1);
        drop(held);
        drop(WorkFolderLock::named(&folder.0, NAME).unwrap());
    }
}
