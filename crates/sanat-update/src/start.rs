use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

const SIGN_VARIABLE: &str = "SANAT_STARTED";
const BETWEEN_LOOKS: Duration = Duration::from_millis(50);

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

pub fn start_watched(mut program: Command, sign: &Path, patience: Duration) -> io::Result<Started> {
    fs::remove_file(sign).or_else(|error| match error.kind() {
        io::ErrorKind::NotFound => Ok(()),
        _ => Err(error),
    })?;
    let mut child = program.env(SIGN_VARIABLE, sign).spawn()?;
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
