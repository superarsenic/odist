use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process;

const PIECE: usize = 1 << 20;
const ATTEMPTS: u32 = 1000;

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
    fs::rename(&unfinished.path, &target)?;
    unfinished.is_kept = true;
    Ok(true)
}

fn folder_of(target: &Path) -> &Path {
    match target.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder,
        _ => Path::new("."),
    }
}

fn create_beside(target: &Path) -> io::Result<(File, Unfinished)> {
    let folder = folder_of(target);
    for attempt in 0..ATTEMPTS {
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
