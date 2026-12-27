use super::changing::{RevisionError, show_revision};
use super::place::{RevisedPart, revised_parts};
use crate::edit::builder::Builder;
use crate::{Bias, Document, Id, Operation, Position, Selection, Transaction, UndoGrouping};
use serde_json::{Map, Value, json};

const VERSIONS: &str = "versions";
const SHOWN: &str = "shown";
const LIST: &str = "list";
const ID: &str = "id";
const NAME: &str = "name";
const CHOICES: &str = "choices";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub id: Id,
    pub name: String,
    choices: Vec<(Id, Id)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Versions {
    pub shown: Option<Id>,
    pub list: Vec<Version>,
}

impl Version {
    fn revision_for(&self, part: &RevisedPart) -> Option<Id> {
        let chosen = self.choices.iter().find(|(known, _)| *known == part.id);
        let chosen = chosen.map(|(_, revision)| *revision);
        let is_there = |id: &Id| part.revisions.iter().any(|one| one.id == *id);
        let first = part.revisions.first().map(|one| one.id);
        chosen.filter(is_there).or(first)
    }

    pub fn is_changed(&self, document: &Document) -> bool {
        let parts = revised_parts(document);
        let mut parts = parts.iter();
        parts.any(|part| self.revision_for(part) != Some(part.shown))
    }

    fn from_value(value: &Value) -> Option<Self> {
        let choices = value.get(CHOICES)?.as_object()?.iter();
        Some(Self {
            id: id_from(value.get(ID)?)?,
            name: value.get(NAME)?.as_str()?.to_owned(),
            choices: choices
                .filter_map(|(part, revision)| Some((Id::parse(part)?, id_from(revision)?)))
                .collect(),
        })
    }

    fn value(&self) -> Value {
        let choices = self.choices.iter();
        let choices: Map<String, Value> = choices
            .map(|(part, revision)| (part.to_string(), revision.to_string().into()))
            .collect();
        json!({ ID: self.id.to_string(), NAME: self.name, CHOICES: choices })
    }
}

impl Versions {
    pub fn of(document: &Document) -> Self {
        let Some(value) = document.details().get(VERSIONS) else {
            return Self::default();
        };
        let list = value.get(LIST).and_then(Value::as_array);
        let list = list.into_iter().flatten();
        let list: Vec<Version> = list.filter_map(Version::from_value).collect();
        let shown = value.get(SHOWN).and_then(id_from);
        Self {
            shown: shown.filter(|shown| list.iter().any(|version| version.id == *shown)),
            list,
        }
    }

    pub fn next_name(&self) -> String {
        let first = self.list.len() + 1;
        let numbered = |number: usize| format!("Version {number}");
        (first..=first * 2)
            .map(numbered)
            .find(|name| self.with_name(name).is_none())
            .unwrap_or_else(|| numbered(first))
    }

    fn with_name(&self, name: &str) -> Option<&Version> {
        self.list.iter().find(|version| version.name == name)
    }

    fn find(&mut self, id: Id) -> Result<&mut Version, RevisionError> {
        let version = self.list.iter_mut().find(|version| version.id == id);
        version.ok_or(RevisionError::Unknown)
    }

    fn value(&self) -> Option<Value> {
        if self.list.is_empty() {
            return None;
        }
        let list: Vec<Value> = self.list.iter().map(Version::value).collect();
        let mut value = Map::new();
        if let Some(shown) = self.shown {
            value.insert(SHOWN.into(), shown.to_string().into());
        }
        value.insert(LIST.into(), list.into());
        Some(value.into())
    }
}

pub fn save_version(
    document: &Document,
    selection: Selection,
    name: &str,
) -> Result<Transaction, RevisionError> {
    let mut versions = Versions::of(document);
    let choices = choices_on_page(document)?;
    let name = match name.trim() {
        "" => versions.next_name(),
        name => name.to_owned(),
    };
    if versions.with_name(&name).is_some() {
        return Err(RevisionError::NamedTwice);
    }
    let id = Id::generate();
    versions.shown = Some(id);
    versions.list.push(Version { id, name, choices });
    Ok(storing(document, selection, &versions))
}

pub fn update_version(
    document: &Document,
    selection: Selection,
    version: Id,
) -> Result<Transaction, RevisionError> {
    let mut versions = Versions::of(document);
    versions.find(version)?.choices = choices_on_page(document)?;
    versions.shown = Some(version);
    Ok(storing(document, selection, &versions))
}

pub fn rename_version(
    document: &Document,
    selection: Selection,
    version: Id,
    name: &str,
) -> Result<Transaction, RevisionError> {
    let mut versions = Versions::of(document);
    let name = name.trim();
    let namesake = versions.with_name(name).map(|other| other.id);
    if namesake.is_some_and(|other| other != version) {
        return Err(RevisionError::NamedTwice);
    }
    let renamed = versions.find(version)?;
    if !name.is_empty() {
        name.clone_into(&mut renamed.name);
    }
    Ok(storing(document, selection, &versions))
}

pub fn delete_version(
    document: &Document,
    selection: Selection,
    version: Id,
) -> Result<Transaction, RevisionError> {
    let mut versions = Versions::of(document);
    versions.find(version)?;
    versions.list.retain(|other| other.id != version);
    versions.shown = versions.shown.filter(|shown| *shown != version);
    Ok(storing(document, selection, &versions))
}

pub fn show_version(
    document: &Document,
    selection: Selection,
    version: Id,
) -> Result<Transaction, RevisionError> {
    let mut versions = Versions::of(document);
    let wanted = versions.find(version)?.clone();
    versions.shown = Some(version);
    let mut builder = Builder::new(document, selection);
    let mut last_place = None;
    for part in revised_parts(document) {
        let Some(revision) = wanted.revision_for(&part).filter(|one| *one != part.shown) else {
            continue;
        };
        let edit = show_revision(builder.document(), selection, part.id, revision)?;
        last_place = edit.selection_after.map(|after| after.caret).or(last_place);
        builder.push_all(edit.operations);
    }
    store(&mut builder, &versions);
    let is_there = |position: &Position| builder.document().holds_position(*position);
    let followed = followed(builder.operations(), selection.caret).filter(is_there);
    let caret = followed
        .or(Some(selection.caret).filter(is_there))
        .or(last_place.filter(is_there))
        .ok_or(RevisionError::Unreadable)?;
    Ok(builder.finish(UndoGrouping::Separate, caret))
}

fn followed(operations: &[Operation], position: Position) -> Option<Position> {
    let mut operations = operations.iter();
    operations.try_fold(position, |position, operation| {
        operation.map_position(position, Bias::Before)
    })
}

fn choices_on_page(document: &Document) -> Result<Vec<(Id, Id)>, RevisionError> {
    let parts = revised_parts(document);
    if parts.is_empty() {
        return Err(RevisionError::NoParts);
    }
    Ok(parts.iter().map(|part| (part.id, part.shown)).collect())
}

fn store(builder: &mut Builder, versions: &Versions) {
    let from = builder.document().details().get(VERSIONS).cloned();
    let to = versions.value();
    if from != to {
        builder.push(Operation::SetDetail {
            name: VERSIONS.into(),
            from,
            to,
        });
    }
}

fn storing(document: &Document, selection: Selection, versions: &Versions) -> Transaction {
    let mut builder = Builder::new(document, selection);
    store(&mut builder, versions);
    builder.finish_keeping_selection()
}

fn id_from(value: &Value) -> Option<Id> {
    Id::parse(value.as_str()?)
}
