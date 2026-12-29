use odist_core::Id;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

const PREFIX: &str = ".importing-";
const IN_USE: &str = "in-use";

pub struct Staging {
    folder: PathBuf,
    lock: Option<File>,
    is_finished: bool,
}

impl Staging {
    pub fn inside(projects: &Path) -> io::Result<Self> {
        fs::create_dir_all(projects)?;
        let folder = projects.join(format!("{PREFIX}{}", Id::generate()));
        fs::create_dir(&folder)?;
        let mut staging = Self {
            folder,
            lock: None,
            is_finished: false,
        };
        let lock = File::create_new(staging.folder.join(IN_USE))?;
        lock.lock()?;
        staging.lock = Some(lock);
        Ok(staging)
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    pub fn finish(mut self, project: &Path) -> io::Result<()> {
        self.lock = None;
        fs::remove_file(self.folder.join(IN_USE))?;
        fs::rename(&self.folder, project)?;
        self.is_finished = true;
        Ok(())
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        self.lock = None;
        if !self.is_finished {
            remove(&self.folder);
        }
    }
}

pub fn remove_unfinished_imports(projects: &Path) {
    let entries = fs::read_dir(projects).into_iter().flatten().flatten();
    for entry in entries {
        let name = entry.file_name();
        let id = name.to_str().and_then(|name| name.strip_prefix(PREFIX));
        let is_own = id.is_some_and(|id| Id::parse(id).is_some());
        let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
        if is_own && is_folder && !is_in_use(&entry.path()) {
            remove(&entry.path());
        }
    }
}

fn is_in_use(folder: &Path) -> bool {
    let lock = File::options().write(true).open(folder.join(IN_USE));
    lock.is_ok_and(|lock| lock.try_lock().is_err())
}

fn remove(folder: &Path) {
    if let Err(error) = fs::remove_dir_all(folder) {
        eprintln!("{} cannot be removed: {error}", folder.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_folders_that_nobody_uses_are_removed() {
        let projects = std::env::temp_dir().join(format!("odist-staging-{}", Id::generate()));
        let used = Staging::inside(&projects).unwrap();
        let left = projects.join(format!("{PREFIX}{}", Id::generate()));
        fs::create_dir_all(left.join("Places")).unwrap();
        fs::write(left.join(IN_USE), "").unwrap();
        fs::write(left.join("Places/One.odist"), "text").unwrap();
        let others = ["Novel", ".importing-mine"].map(|name| projects.join(name));
        for other in &others {
            fs::create_dir(other).unwrap();
        }
        remove_unfinished_imports(&projects);
        assert!(!left.exists() && used.folder().exists());
        assert!(others.iter().all(|other| other.exists()));
        let project = projects.join("World");
        used.finish(&project).unwrap();
        assert_eq!(fs::read_dir(&project).unwrap().count(), 0);
        drop(Staging::inside(&projects).unwrap());
        assert_eq!(fs::read_dir(&projects).unwrap().count(), 3);
        fs::remove_dir_all(&projects).unwrap();
    }
}
