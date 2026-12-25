use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process;
use std::time::Duration;

const PIECE: usize = 1 << 20;
const NAMES: u32 = 1000;
const ATTEMPTS: u32 = 5;
const PAUSE: Duration = Duration::from_millis(40);

struct Unfinished {
    path: PathBuf,
    is_kept: bool,
}

impl Drop for Unfinished {
    fn drop(&mut self) {
        if !self.is_kept {
            let _ = fs::remove_file(&self.path);
        }
    }
}

pub(crate) fn check_target(target: &Path) -> io::Result<PathBuf> {
    if target.file_name().is_none() {
        return Err(ErrorKind::InvalidFilename.into());
    }
    let real = match fs::canonicalize(target) {
        Ok(real) => real,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            if !fs::metadata(folder_of(target))?.is_dir() {
                return Err(ErrorKind::NotADirectory.into());
            }
            return Ok(target.to_owned());
        }
        Err(error) => return Err(error),
    };
    let known = fs::metadata(&real)?;
    if known.is_dir() {
        return Err(ErrorKind::IsADirectory.into());
    }
    if known.permissions().readonly() {
        return Err(ErrorKind::PermissionDenied.into());
    }
    patiently(|| ask_to_replace(&real))?;
    Ok(real)
}

pub(crate) fn replace(
    target: &Path,
    bytes: &[u8],
    is_cancelled: impl Fn() -> bool,
) -> io::Result<bool> {
    let target = check_target(target)?;
    let (mut file, mut unfinished) = create_beside(&target)?;
    for piece in bytes.chunks(PIECE) {
        if is_cancelled() {
            return Ok(false);
        }
        file.write_all(piece)?;
    }
    if let Ok(known) = fs::metadata(&target) {
        file.set_permissions(known.permissions())?;
    }
    file.sync_all()?;
    drop(file);
    if is_cancelled() {
        return Ok(false);
    }
    if let Err(error) = patiently(|| fs::rename(&unfinished.path, &target)) {
        ask_to_replace(&target)?;
        return Err(error);
    }
    unfinished.is_kept = true;
    Ok(true)
}

fn patiently(work: impl Fn() -> io::Result<()>) -> io::Result<()> {
    let mut done = work();
    for _ in 1..ATTEMPTS {
        if !matches!(&done, Err(error) if error.kind() != ErrorKind::NotFound) {
            break;
        }
        std::thread::sleep(PAUSE);
        done = work();
    }
    done
}

#[cfg(windows)]
fn ask_to_replace(file: &Path) -> io::Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    const DELETE: u32 = 0x0001_0000;
    const SHARED_WITH_ALL: u32 = 7;
    const SHARING_VIOLATION: i32 = 32;

    let mut options = OpenOptions::new();
    options.access_mode(DELETE).share_mode(SHARED_WITH_ALL);
    match options.open(file) {
        Err(error) if error.raw_os_error() == Some(SHARING_VIOLATION) => {
            Err(ErrorKind::ResourceBusy.into())
        }
        _ => Ok(()),
    }
}

#[cfg(not(windows))]
fn ask_to_replace(_: &Path) -> io::Result<()> {
    Ok(())
}

fn folder_of(target: &Path) -> &Path {
    match target.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder,
        _ => Path::new("."),
    }
}

fn create_beside(target: &Path) -> io::Result<(File, Unfinished)> {
    let folder = folder_of(target);
    for attempt in 0..NAMES {
        let path = folder.join(format!(".scribe-{}-{attempt}.pdf.part", process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => {
                let is_kept = false;
                return Ok((file, Unfinished { path, is_kept }));
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(ErrorKind::AlreadyExists.into())
}
