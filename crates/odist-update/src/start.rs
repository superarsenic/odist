use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::thread;
use std::time::{Duration, Instant};

const SIGN_VARIABLE: &str = "ODIST_STARTED";
const FAILED_VARIABLE: &str = "ODIST_UPDATE_FAILED";
const BETWEEN_LOOKS: Duration = Duration::from_millis(50);
const BUSY_AT_MOST: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Started {
    Yes,
    EndedEarly,
    SaidNothing,
}

pub fn confirm_start() -> io::Result<()> {
    match env::var_os(SIGN_VARIABLE).map(PathBuf::from) {
        Some(sign) => fs::write(sign, []),
        None => Ok(()),
    }
}

pub fn has_update_failed() -> bool {
    env::var_os(FAILED_VARIABLE).is_some()
}

pub fn start_when_free(program: &mut Command) -> io::Result<Child> {
    let end = Instant::now() + BUSY_AT_MOST;
    loop {
        match program.spawn() {
            Err(error)
                if error.kind() == io::ErrorKind::ExecutableFileBusy && Instant::now() < end =>
            {
                thread::sleep(BETWEEN_LOOKS);
            }
            started => return started,
        }
    }
}

pub(crate) fn start_unwatched(mut program: Command) -> io::Result<()> {
    program.env_remove(SIGN_VARIABLE).env(FAILED_VARIABLE, "1");
    start_when_free(&mut program).map(drop)
}

pub fn start_watched(mut program: Command, sign: &Path, patience: Duration) -> io::Result<Started> {
    fs::remove_file(sign).or_else(|error| match error.kind() {
        io::ErrorKind::NotFound => Ok(()),
        _ => Err(error),
    })?;
    program.env(SIGN_VARIABLE, sign).env_remove(FAILED_VARIABLE);
    let mut child = start_when_free(&mut program)?;
    let end = Instant::now() + patience;
    loop {
        let has_ended = child.try_wait()?.is_some();
        if sign.exists() {
            fs::remove_file(sign).ok();
            return Ok(Started::Yes);
        }
        if has_ended {
            return Ok(Started::EndedEarly);
        }
        if Instant::now() >= end {
            child.kill()?;
            child.wait()?;
            return Ok(Started::SaidNothing);
        }
        thread::sleep(BETWEEN_LOOKS);
    }
}
