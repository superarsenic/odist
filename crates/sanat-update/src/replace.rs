use crate::error::UpdateError;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const FORMER: &str = ".former";
const NEW: &str = ".new";

fn beside(program: &Path, ending: &str) -> PathBuf {
    let mut name = OsString::from(".");
    name.push(program.file_name().unwrap_or_default());
    name.push(ending);
    program.with_file_name(name)
}

pub fn former_of(program: &Path) -> PathBuf {
    beside(program, FORMER)
}

pub fn new_beside(program: &Path) -> PathBuf {
    beside(program, NEW)
}

fn remove(path: &Path) -> io::Result<()> {
    let removed = match path.symlink_metadata() {
        Ok(about) if about.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(error) => Err(error),
    };
    match removed {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        removed => removed,
    }
}

pub fn remove_former(program: &Path) -> io::Result<()> {
    remove(&former_of(program))
}

#[derive(Debug)]
#[must_use]
pub struct Replaced {
    program: PathBuf,
}

pub fn replace(program: &Path, new: &Path) -> Result<Replaced, UpdateError> {
    let former = former_of(program);
    if program.is_file() {
        fs::set_permissions(new, program.metadata()?.permissions())?;
    }
    remove(&former)?;
    fs::rename(program, &former)?;
    if let Err(error) = fs::rename(new, program) {
        fs::rename(&former, program)?;
        return Err(error.into());
    }
    Ok(Replaced {
        program: program.to_owned(),
    })
}

impl Replaced {
    pub fn program(&self) -> &Path {
        &self.program
    }

    pub fn undo(self) -> Result<(), UpdateError> {
        let failed = new_beside(&self.program);
        remove(&failed)?;
        fs::rename(&self.program, &failed)?;
        fs::rename(former_of(&self.program), &self.program)?;
        remove(&failed).ok();
        Ok(())
    }
}
