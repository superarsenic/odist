use crate::error::UpdateError;
use crate::release::ReleaseFile;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::ops::ControlFlow;
use std::path::Path;

const PIECE: usize = 64 * 1024;

pub fn receive(
    mut from: impl Read,
    file: &ReleaseFile,
    to: &Path,
    mut progress: impl FnMut(u64) -> ControlFlow<()>,
) -> Result<(), UpdateError> {
    let received = write_checked(&mut from, file, to, &mut progress);
    if received.is_err() {
        fs::remove_file(to).ok();
    }
    received
}

fn write_checked(
    from: &mut impl Read,
    file: &ReleaseFile,
    to: &Path,
    progress: &mut impl FnMut(u64) -> ControlFlow<()>,
) -> Result<(), UpdateError> {
    let mut target = File::create(to)?;
    let mut hash = Sha256::new();
    let mut piece = vec![0; PIECE];
    let mut size = 0;
    loop {
        let length = match from.read(&mut piece) {
            Ok(0) => break,
            Ok(length) => length,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(UpdateError::Download(error)),
        };
        size += length as u64;
        if size > file.size {
            return Err(UpdateError::Changed);
        }
        hash.update(&piece[..length]);
        target.write_all(&piece[..length])?;
        if progress(size).is_break() {
            return Err(UpdateError::Stopped);
        }
    }
    let is_released = size == file.size && hash.finalize()[..] == file.hash;
    if !is_released {
        return Err(UpdateError::Changed);
    }
    target.sync_all()?;
    Ok(())
}
