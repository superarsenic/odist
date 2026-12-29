use crate::Cancel;
use crate::chapter_import::has_extension;
use crate::vault_import::NOTE_EXTENSIONS;
use std::cmp::Reverse;
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

struct VaultFile {
    path: String,
    compared: String,
    is_note: bool,
}

#[derive(Default)]
pub struct VaultFiles {
    vault: PathBuf,
    files: Vec<VaultFile>,
    by_name: HashMap<String, Vec<usize>>,
    unread: Vec<String>,
}

impl VaultFiles {
    pub fn of(vault: &Path, cancel: &Cancel) -> io::Result<Self> {
        let mut found = Self {
            vault: vault.to_owned(),
            ..Self::default()
        };
        found.add_folder(vault, "")?;
        let mut folders: Vec<String> = found.take_folders(vault, "");
        while let Some(folder) = folders.pop().filter(|_| !cancel.is_cancelled()) {
            let place = inside(vault, &folder);
            if found.add_folder(&place, &folder).is_err() {
                found.unread.push(folder);
                continue;
            }
            folders.extend(found.take_folders(&place, &folder));
        }
        found.files.sort_by(|one, other| one.path.cmp(&other.path));
        for (index, file) in found.files.iter().enumerate() {
            let name = file.compared.rsplit('/').next().unwrap_or(&file.compared);
            let same = found.by_name.entry(name.to_owned()).or_default();
            same.push(index);
        }
        found.unread.sort();
        Ok(found)
    }

    fn entries(place: &Path) -> io::Result<Vec<(String, fs::FileType)>> {
        let mut entries = Vec::new();
        for entry in fs::read_dir(place)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.starts_with('.') {
                entries.push((name, entry.file_type()?));
            }
        }
        Ok(entries)
    }

    fn add_folder(&mut self, place: &Path, folder: &str) -> io::Result<()> {
        for (name, kind) in Self::entries(place)? {
            let path = joined(folder, &name);
            if kind.is_file() {
                self.files.push(VaultFile {
                    compared: path.to_lowercase(),
                    is_note: has_extension(Path::new(&name), &NOTE_EXTENSIONS),
                    path,
                });
            } else if !kind.is_dir() {
                self.unread.push(path);
            }
        }
        Ok(())
    }

    fn take_folders(&self, place: &Path, folder: &str) -> Vec<String> {
        let entries = Self::entries(place).unwrap_or_default().into_iter();
        let folders = entries.filter(|(_, kind)| kind.is_dir());
        folders.map(|(name, _)| joined(folder, &name)).collect()
    }

    pub fn notes(&self) -> impl Iterator<Item = usize> {
        let files = self.files.iter().enumerate();
        files
            .filter(|(_, file)| file.is_note)
            .map(|(index, _)| index)
    }

    pub fn others(&self) -> impl Iterator<Item = usize> {
        let files = self.files.iter().enumerate();
        files
            .filter(|(_, file)| !file.is_note)
            .map(|(index, _)| index)
    }

    pub fn unread(&self) -> impl Iterator<Item = &str> {
        self.unread.iter().map(String::as_str)
    }

    pub fn is_note(&self, file: usize) -> bool {
        self.files.get(file).is_some_and(|file| file.is_note)
    }

    pub fn path_of(&self, file: usize) -> &str {
        self.files.get(file).map_or("", |file| &file.path)
    }

    pub fn folder_of(&self, file: usize) -> &str {
        let path = self.path_of(file);
        path.rsplit_once('/').map_or("", |(folder, _)| folder)
    }

    pub fn place_of(&self, file: usize) -> Option<PathBuf> {
        let file = self.files.get(file)?;
        Some(inside(&self.vault, &file.path))
    }

    pub fn find(&self, address: &str, folder: &str) -> Option<usize> {
        let address = address.trim().replace('\\', "/").to_lowercase();
        let folder = folder.to_lowercase();
        let is_relative = address.starts_with("./") || address.starts_with("../");
        let wanted = if is_relative {
            resolved(&folder, &address)?
        } else {
            address.trim_start_matches('/').to_owned()
        };
        let as_note = format!("{wanted}.md");
        [wanted, as_note].iter().find_map(|wanted| {
            let name = wanted.rsplit('/').next()?;
            let beside = joined(&folder, wanted);
            let ending = format!("/{wanted}");
            let same = self.by_name.get(name)?.iter().copied();
            let fitting = same.filter_map(|index| {
                let path = &self.files.get(index)?.compared;
                let is_whole = path == wanted;
                let fits = is_whole || (!is_relative && path.ends_with(&ending));
                let depth = path.matches('/').count();
                fits.then_some((Reverse(*path == beside), Reverse(is_whole), depth, index))
            });
            fitting.min().map(|(.., index)| index)
        })
    }
}

fn joined(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        name.to_owned()
    } else {
        format!("{folder}/{name}")
    }
}

fn inside(vault: &Path, path: &str) -> PathBuf {
    let mut place = vault.to_owned();
    place.extend(path.split('/'));
    place
}

fn resolved(folder: &str, address: &str) -> Option<String> {
    let mut parts: Vec<&str> = folder.split('/').filter(|part| !part.is_empty()).collect();
    for part in address.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}
