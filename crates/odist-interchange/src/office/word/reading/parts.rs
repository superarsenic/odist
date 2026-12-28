use super::format::Theme;
use crate::ImportError;
use crate::budget::Budget;
use crate::office::archive::Archive;
use crate::office::tree::{Element, MAX_PART_BYTES};
use std::collections::HashMap;

const MAIN_PART: &str = "word/document.xml";

#[derive(Clone, Debug)]
pub struct Relation {
    kind: String,
    pub target: String,
    pub is_external: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Relations {
    all: HashMap<String, Relation>,
    folder: String,
}

impl Relations {
    fn read(archive: &mut Archive, part: &str, budget: &Budget) -> Result<Self, ImportError> {
        let (folder, name) = part.rsplit_once('/').unwrap_or(("", part));
        let path = resolved(folder, &format!("_rels/{name}.rels"));
        let mut relations = Self {
            folder: folder.to_owned(),
            ..Self::default()
        };
        let Some(bytes) = archive.read(&path, MAX_PART_BYTES)? else {
            return Ok(relations);
        };
        let read = Element::read(&bytes, budget)?;
        for relation in read.elements() {
            let value = |name| relation.attribute(name).map(str::to_owned);
            if let (Some(id), Some(kind), Some(target)) =
                (value("Id"), value("Type"), value("Target"))
            {
                let kind = kind.rsplit('/').next().unwrap_or_default().to_owned();
                let is_external = relation.attribute("TargetMode") == Some("External");
                let relation = Relation {
                    kind,
                    target,
                    is_external,
                };
                relations.all.insert(id, relation);
            }
        }
        Ok(relations)
    }

    pub fn add(&mut self, id: String, target: &str, is_external: bool) {
        let relation = Relation {
            kind: String::new(),
            target: target.to_owned(),
            is_external,
        };
        self.all.insert(id, relation);
    }

    pub fn get(&self, id: &str) -> Option<&Relation> {
        self.all.get(id)
    }

    pub fn path(&self, relation: &Relation) -> Option<String> {
        (!relation.is_external).then(|| resolved(&self.folder, &relation.target))
    }

    fn path_of_kind(&self, kind: &str) -> Option<String> {
        let mut found: Vec<String> = self
            .all
            .values()
            .filter(|relation| relation.kind == kind)
            .filter_map(|relation| self.path(relation))
            .collect();
        found.sort();
        found.into_iter().next()
    }
}

fn resolved(folder: &str, target: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    let from = if target.starts_with('/') { "" } else { folder };
    for part in from.split('/').chain(target.split('/')) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    parts.join("/")
}

#[derive(Default)]
pub struct Parts {
    pub document: Element,
    pub relations: [Relations; 3],
    pub notes: [Option<Element>; 2],
    pub styles: Option<Element>,
    pub settings: Option<Element>,
    pub comments: Option<Element>,
    pub threads: Option<Element>,
    pub core: Option<Element>,
    pub own_details: Option<Element>,
    pub theme: Theme,
    pub numbering: Option<Element>,
    pub is_open_document: bool,
}

impl Parts {
    pub fn read(archive: &mut Archive, budget: &Budget) -> Result<Self, ImportError> {
        let package = Relations::read(archive, "", budget)?;
        let main = package.path_of_kind("officeDocument");
        let main = main.unwrap_or_else(|| MAIN_PART.to_owned());
        let relations = Relations::read(archive, &main, budget)?;
        let document = part(archive, Some(main), budget)?.ok_or(ImportError::NotAnOfficeFile)?;
        if &*document.name != "w:document" {
            return Err(ImportError::NotAnOfficeFile);
        }
        let mut related = |kind| part(archive, relations.path_of_kind(kind), budget);
        let notes = [related("footnotes")?, related("endnotes")?];
        let styles = related("styles")?;
        let settings = related("settings")?;
        let comments = related("comments")?;
        let threads = related("commentsExtended")?;
        let numbering = related("numbering")?;
        let theme = related("theme")?;
        let core = part(archive, package.path_of_kind("core-properties"), budget)?;
        let core = match core {
            None => part(archive, package.path_of_kind("coreProperties"), budget)?,
            core => core,
        };
        let own_details = package.path_of_kind("custom-properties");
        let own_details = own_details.or_else(|| package.path_of_kind("customProperties"));
        let of_notes = |archive: &mut Archive, kind| match relations.path_of_kind(kind) {
            Some(path) => Relations::read(archive, &path, budget),
            None => Ok(Relations::default()),
        };
        let own_details = part(archive, own_details, budget)?;
        let of_footnotes = of_notes(archive, "footnotes")?;
        let of_endnotes = of_notes(archive, "endnotes")?;
        Ok(Self {
            document,
            relations: [relations, of_footnotes, of_endnotes],
            notes,
            styles,
            settings,
            comments,
            threads,
            core,
            own_details,
            theme: theme.as_ref().map(Theme::read).unwrap_or_default(),
            numbering,
            is_open_document: false,
        })
    }
}

fn part(
    archive: &mut Archive,
    path: Option<String>,
    budget: &Budget,
) -> Result<Option<Element>, ImportError> {
    let Some(path) = path else {
        return Ok(None);
    };
    let bytes = archive.read(&path, MAX_PART_BYTES)?;
    bytes.map(|bytes| Element::read(&bytes, budget)).transpose()
}

#[cfg(test)]
mod tests {
    use super::resolved;

    #[test]
    fn paths_stay_inside_the_file() {
        for (folder, target, path) in [
            ("word", "media/a.png", "word/media/a.png"),
            ("word", "/word/b.xml", "word/b.xml"),
            ("word", "../docProps/c.xml", "docProps/c.xml"),
            ("word", "../../../d", "d"),
            ("", "./word/e.xml", "word/e.xml"),
        ] {
            assert_eq!(resolved(folder, target), path);
        }
    }
}
