use super::included::{INCLUDED_EXTENSIONS, IncludedExtension};
use super::package::{
    EXTENSION_ENDING, ExtensionPackage, ExtensionProblem, MAX_EXTENSION_BYTES, is_extension_id,
};
use crate::ComputerSettings;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};

const FOLDER: &str = "extensions";
const SWITCHED: &str = "extension/";
pub(crate) const COMMUNITY: &str = "communityExtensions";

#[derive(Debug)]
pub struct InstalledExtension {
    pub id: String,
    pub package: Result<ExtensionPackage, ExtensionProblem>,
}

#[derive(Clone, Debug)]
pub struct InstalledExtensions {
    folder: PathBuf,
}

impl InstalledExtensions {
    pub fn in_folder(data_folder: &Path) -> Self {
        Self {
            folder: data_folder.join(FOLDER),
        }
    }

    pub fn list(&self) -> Vec<InstalledExtension> {
        let entries = fs::read_dir(&self.folder).into_iter().flatten().flatten();
        let mut found: Vec<_> = entries
            .filter_map(|entry| installed(&entry.path()))
            .collect();
        found.sort_by_cached_key(|one| (one.name().to_lowercase(), one.id.clone()));
        found
    }

    pub fn install(&self, file: &Path) -> Result<ExtensionPackage, ExtensionProblem> {
        let bytes = read_small(file)?;
        let package = ExtensionPackage::read(&bytes)?;
        fs::create_dir_all(&self.folder)?;
        odist_pdf::replace(&self.file_of(&package.id), &bytes, || false)?;
        Ok(package)
    }

    pub fn remove(&self, id: &str) -> io::Result<()> {
        if !is_extension_id(id) {
            return Err(ErrorKind::InvalidInput.into());
        }
        match fs::remove_file(self.file_of(id)) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }

    fn file_of(&self, id: &str) -> PathBuf {
        self.folder.join(format!("{id}.{EXTENSION_ENDING}"))
    }
}

impl InstalledExtension {
    pub fn name(&self) -> &str {
        match &self.package {
            Ok(package) => &package.name,
            Err(_) => &self.id,
        }
    }
}

fn installed(file: &Path) -> Option<InstalledExtension> {
    let name = file.file_name()?.to_str()?;
    let id = name.strip_suffix(EXTENSION_ENDING)?.strip_suffix('.')?;
    if !is_extension_id(id) {
        return None;
    }
    let package = read_small(file)
        .and_then(|bytes| ExtensionPackage::read(&bytes))
        .and_then(|package| match package.id == id {
            true => Ok(package),
            false => Err(ExtensionProblem::Damaged("id")),
        });
    Some(InstalledExtension {
        id: id.to_owned(),
        package,
    })
}

fn read_small(file: &Path) -> Result<Vec<u8>, ExtensionProblem> {
    let mut bytes = Vec::new();
    let limit = MAX_EXTENSION_BYTES as u64 + 1;
    File::open(file)?.take(limit).read_to_end(&mut bytes)?;
    Ok(bytes)
}

impl ComputerSettings {
    pub fn used_extensions(&self, extensions: &InstalledExtensions) -> Vec<ExtensionPackage> {
        let included = INCLUDED_EXTENSIONS.iter();
        let included = included.filter(|extension| self.is_on(extension.switch));
        let mut used: Vec<_> = included.filter_map(IncludedExtension::package).collect();
        if self.uses_community_extensions() {
            let list = extensions.list().into_iter();
            let on = list.filter(|extension| self.is_extension_on(&extension.id));
            used.extend(on.filter_map(|extension| extension.package.ok()));
        }
        used
    }

    pub fn uses_community_extensions(&self) -> bool {
        let kept = self.get(COMMUNITY);
        kept.and_then(|kept| kept.as_bool()).unwrap_or(false)
    }

    pub fn use_community_extensions(&self, on: bool) {
        self.set(COMMUNITY, on.into());
    }

    pub fn is_extension_on(&self, id: &str) -> bool {
        let kept = self.get(&format!("{SWITCHED}{id}"));
        kept.and_then(|kept| kept.as_bool()).unwrap_or(true)
    }

    pub fn turn_extension(&self, id: &str, on: bool) {
        self.set(&format!("{SWITCHED}{id}"), on.into());
    }

    pub fn forget_extension(&self, id: &str) {
        self.remove(&format!("{SWITCHED}{id}"));
    }
}
