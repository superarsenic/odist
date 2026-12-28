use crate::error::UpdateError;
use crate::replace::{beside, former_of, new_beside, remove, replace};
use crate::source::{Offer, Source};
use crate::start::{Started, start_unwatched, start_watched};
use std::env;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::io;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

const BUNDLE_ENDING: &str = "app";
const PROGRAM_IN_BUNDLE: &str = "Contents/MacOS/odist";
const PACKED_ENDING: &str = ".zip";
const PACKED: &str = ".packed";
const UNPACKED: &str = ".unpacked";
const SIGN: &str = ".started";
const WAITS_AT_MOST: Duration = Duration::from_secs(24 * 60 * 60);
const UNPACKER: &str = "/usr/bin/ditto";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Restarted {
    New,
    Former,
}

#[derive(Clone, Debug)]
pub struct Installation {
    program: PathBuf,
}

impl Installation {
    pub fn of_this_program() -> io::Result<Self> {
        Ok(Self::of(&env::current_exe()?))
    }

    pub fn of(executable: &Path) -> Self {
        let is_bundle = |folder: &&Path| {
            folder.extension() == Some(OsStr::new(BUNDLE_ENDING))
                && folder.join(PROGRAM_IN_BUNDLE) == executable
        };
        let program = executable.ancestors().find(is_bundle);
        Self {
            program: program.unwrap_or(executable).to_owned(),
        }
    }

    pub fn program(&self) -> &Path {
        &self.program
    }

    fn executable(&self) -> PathBuf {
        let inside = self.program.join(PROGRAM_IN_BUNDLE);
        if inside.is_file() {
            inside
        } else {
            self.program.clone()
        }
    }

    pub fn fetch(
        &self,
        source: &Source,
        offer: &Offer,
        progress: impl FnMut(u64) -> ControlFlow<()>,
    ) -> Result<(), UpdateError> {
        let new = new_beside(&self.program);
        remove(&new)?;
        if !offer.file.name.ends_with(PACKED_ENDING) {
            return source.fetch(offer, &new, progress);
        }
        let packed = beside(&self.program, PACKED);
        source.fetch(offer, &packed, progress)?;
        let unpacked = self.unpack(&packed, &new);
        remove(&packed)?;
        unpacked
    }

    fn unpack(&self, packed: &Path, new: &Path) -> Result<(), UpdateError> {
        let folder = beside(&self.program, UNPACKED);
        remove(&folder)?;
        let done = Command::new(UNPACKER)
            .args(["-x", "-k"])
            .args([packed, &folder])
            .status()?;
        let found = if done.success() {
            bundle_in(&folder)
        } else {
            Err(UpdateError::Unreadable)
        };
        let moved = found.and_then(|bundle| {
            File::open(&bundle)?.set_modified(SystemTime::now())?;
            Ok(fs::rename(bundle, new)?)
        });
        remove(&folder)?;
        moved
    }

    pub fn restart(
        &self,
        arguments: &[OsString],
        patience: Duration,
    ) -> Result<Restarted, UpdateError> {
        let has_started = match replace(&self.program, &new_beside(&self.program)) {
            Ok(replaced) => {
                let sign = beside(&self.program, SIGN);
                let started = start_watched(self.command(arguments), &sign, patience);
                let has_started = matches!(started, Ok(Started::Yes));
                if !has_started {
                    replaced.undo()?;
                }
                has_started
            }
            Err(_) => false,
        };
        if has_started {
            return Ok(Restarted::New);
        }
        start_unwatched(self.command(arguments))?;
        Ok(Restarted::Former)
    }

    fn command(&self, arguments: &[OsString]) -> Command {
        let mut command = Command::new(self.executable());
        command.args(arguments);
        command
    }

    pub fn tidy(&self) -> io::Result<()> {
        remove(&former_of(&self.program))?;
        let new = new_beside(&self.program);
        if may_be_waiting(&new) {
            return Ok(());
        }
        remove(&new)
    }
}

fn may_be_waiting(new: &Path) -> bool {
    let changed = new.metadata().and_then(|about| about.modified());
    changed.is_ok_and(|changed| {
        let age = SystemTime::now().duration_since(changed);
        age.map_or(true, |age| age < WAITS_AT_MOST)
    })
}

fn bundle_in(folder: &Path) -> Result<PathBuf, UpdateError> {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.join(PROGRAM_IN_BUNDLE).is_file() {
            return Ok(path);
        }
    }
    Err(UpdateError::Unreadable)
}
