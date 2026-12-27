use std::collections::HashSet;
use std::io;
use std::path::Path;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

#[cfg(unix)]
type FileIdentity = (u64, u64);
#[cfg(not(unix))]
type FileIdentity = std::path::PathBuf;

#[derive(Clone, PartialEq, Eq, Hash)]
struct FileKey(FileIdentity);

static READING: Mutex<()> = Mutex::new(());
static OPEN_FILES: LazyLock<Mutex<HashSet<FileKey>>> = LazyLock::new(Mutex::default);

pub(crate) struct Claim(FileKey);

impl Claim {
    pub(crate) fn on(path: &Path) -> io::Result<Option<Self>> {
        let key = key_of(path)?;
        let _nobody_reads = reading();
        let is_free = open_files().insert(key.clone());
        Ok(is_free.then(|| Self(key)))
    }
}

pub(crate) struct ReadingClaim {
    _guard: MutexGuard<'static, ()>,
}

impl ReadingClaim {
    pub(crate) fn on(path: &Path) -> io::Result<Option<Self>> {
        let key = key_of(path)?;
        let guard = reading();
        let is_free = !open_files().contains(&key);
        Ok(is_free.then_some(Self { _guard: guard }))
    }
}

fn reading() -> MutexGuard<'static, ()> {
    READING.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Drop for Claim {
    fn drop(&mut self) {
        open_files().remove(&self.0);
    }
}

fn open_files() -> MutexGuard<'static, HashSet<FileKey>> {
    OPEN_FILES.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(unix)]
fn key_of(path: &Path) -> io::Result<FileKey> {
    use std::os::unix::fs::MetadataExt;
    let file = path.metadata()?;
    Ok(FileKey((file.dev(), file.ino())))
}

#[cfg(not(unix))]
fn key_of(path: &Path) -> io::Result<FileKey> {
    path.canonicalize().map(FileKey)
}
