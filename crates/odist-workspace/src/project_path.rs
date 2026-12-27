use std::fmt;
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProjectPath(String);

impl ProjectPath {
    pub fn new(text: &str) -> Option<Self> {
        Self::from_relative(Path::new(text))
    }

    pub fn of(project: &Path, file: &Path) -> Option<Self> {
        Self::from_relative(file.strip_prefix(project).ok()?)
    }

    fn from_relative(path: &Path) -> Option<Self> {
        let parts: Option<Vec<&str>> = path
            .components()
            .map(|part| match part {
                Component::Normal(name) => name.to_str(),
                _ => None,
            })
            .collect();
        let parts = parts.filter(|parts| !parts.is_empty())?;
        Some(Self(parts.join("/")))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn inside(&self, project: &Path) -> PathBuf {
        let mut path = project.to_owned();
        path.extend(self.0.split('/'));
        path
    }

    pub fn file_name(&self) -> &str {
        self.0.rsplit('/').next().unwrap_or(&self.0)
    }

    pub fn title(&self) -> &str {
        let name = self.file_name();
        match name.rsplit_once('.') {
            Some((title, _)) if !title.is_empty() => title,
            _ => name,
        }
    }

    pub fn folder(&self) -> Option<&str> {
        self.0.rsplit_once('/').map(|(folder, _)| folder)
    }

    #[must_use]
    pub fn after_renaming(&self, from: &Self, to: &Self) -> Self {
        match self.0.strip_prefix(from.as_str()) {
            Some("") => to.clone(),
            Some(rest) if rest.starts_with('/') => Self(format!("{to}{rest}")),
            _ => self.clone(),
        }
    }
}

impl fmt::Display for ProjectPath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}
