mod journal;
mod left_out;
mod pages;
mod private_copy;
mod rows;
mod tree;

use crate::chapter_type::chapter_type;
use crate::check::CheckValue;
use crate::claim::Claim;
use crate::document_store::{DocumentStore, NewFile, Setting, now_ms};
use crate::files::{free_name_of_kind, if_present};
use crate::journal_state::{State, state_in_file};
use crate::saved_rows::{ANNOTATIONS, DETAILS, NODES};
use crate::schema::{check_format, numbers_in_header};
use crate::sidecars::{expects_a_journal, has_journal, rollback_is_harmless};
use crate::{StoreError, log};
pub use left_out::LeftOut;
use odist_core::{Annotation, Attributes, Document, DocumentParts, Id, LogEntry};
use odist_interchange::{Asset, assets_used_by};
use pages::{Cell, Layout, Pages, Record, Tree};
use private_copy::{PrivateFolder, connect, copy_to, has_unreadable_journal};
use rows::{
    FoundNode, Problem, annotation_from, annotation_records, cell, check_of, check_of_annotation,
    check_of_node, id, node_from, node_records, text,
};
use rusqlite::Connection;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

const RESCUED: &str = "rescued";
const DOCUMENTS: &str = "documents";
const SETTINGS: &str = "settings";
const ASSETS: &str = "assets";
const DETAIL_COLUMNS: usize = 3;

struct Source {
    pages: Pages,
    roots: HashMap<String, usize>,
    connection: Option<Connection>,
    journal: Journal,
}

#[derive(Clone, Copy)]
struct Journal {
    fits: Option<bool>,
    is_unreadable: bool,
}

struct Rescued {
    document: Document,
    created_ms: i64,
    assets: Vec<Asset>,
    settings: Vec<Setting>,
    log: Vec<LogEntry>,
    is_verified: bool,
    left_out: Vec<LeftOut>,
}

struct Head {
    document: Option<Id>,
    others: usize,
    created_ms: i64,
    check: Option<CheckValue>,
}

fn roots_of(connection: &Connection) -> rusqlite::Result<HashMap<String, usize>> {
    let query = "SELECT name, rootpage FROM sqlite_schema WHERE type = 'table'";
    let mut query = connection.prepare(query)?;
    let roots = query.query_map([], |row| Ok((row.get(0)?, row.get::<_, u32>(1)?)))?;
    let roots = roots.map(|root| root.map(|(name, page)| (name, page as usize)));
    roots.collect()
}

fn no_paragraphs() -> StoreError {
    StoreError::Unreadable("the paragraphs".to_owned())
}

fn is_damage(error: &StoreError) -> bool {
    matches!(
        error,
        StoreError::Unreadable(_) | StoreError::NotAnOdistFile
    )
}

impl Source {
    fn copy_of(path: &Path, folder: &Path, with_journal: bool) -> Result<Self, StoreError> {
        let copy = copy_to(path, folder, with_journal)?;
        let in_file = state_in_file(&copy).ok().flatten();
        let mut connection = connect(&copy).ok();
        let mut journal = Journal {
            fits: None,
            is_unreadable: false,
        };
        let mut roots = HashMap::new();
        if let Some(open) = &connection {
            journal.is_unreadable = has_unreadable_journal(open, &copy).unwrap_or(true);
            let with_journal = State::read(open).ok();
            let states = in_file.zip(with_journal);
            journal.fits = states.map(|(file, with_journal)| file.journal_fits(with_journal));
            match roots_of(open) {
                Ok(found) => roots = found,
                Err(_) => connection = None,
            }
        }
        Ok(Self {
            pages: Pages::of(std::fs::read(&copy)?),
            roots,
            connection,
            journal,
        })
    }

    fn root(&self, table: &str) -> Option<usize> {
        self.roots.get(table).copied()
    }

    fn table(&self, table: &str) -> Tree {
        self.pages.tree(self.root(table), Layout::Keyed)
    }

    fn head(&self) -> Head {
        let tree = self.table(DOCUMENTS);
        let number = |cell: &Cell| match cell {
            Cell::Integer(number) => Some(*number),
            _ => None,
        };
        let documents = tree.records.iter().filter_map(|record| {
            let document = id(cell(record, 0))?;
            let created_ms = number(cell(record, 1));
            Some((created_ms.unwrap_or_else(now_ms), document, record))
        });
        let mut documents: Vec<_> = documents.collect();
        documents.sort_by_key(|(created_ms, document, _)| (*created_ms, *document));
        let first = documents.first();
        let check = first.and_then(|(_, _, record)| match cell(record, 2) {
            Cell::Blob(bytes) => Some(CheckValue::from_bytes(bytes.as_slice().try_into().ok()?)),
            _ => None,
        });
        Head {
            document: first.map(|(_, document, _)| *document),
            others: documents.len().saturating_sub(1),
            created_ms: first.map_or_else(now_ms, |(created_ms, _, _)| *created_ms),
            check,
        }
    }

    fn log(&self, document: Id) -> Result<Vec<LogEntry>, StoreError> {
        let connection = self.connection.as_ref().ok_or(StoreError::Missing)?;
        let entries = log::read(connection, document)?;
        log::head(connection, document)?;
        Ok(entries)
    }
}

struct Reading<'a> {
    source: &'a Source,
    document: Option<Id>,
    sum: CheckValue,
    left_out: Vec<LeftOut>,
}

fn most_common_document(records: &[Record]) -> Option<Id> {
    let mut counts: HashMap<Id, usize> = HashMap::new();
    for document in records.iter().filter_map(|record| id(cell(record, 1))) {
        *counts.entry(document).or_default() += 1;
    }
    let most = counts.into_iter().max_by_key(|(id, count)| (*count, *id));
    most.map(|(document, _)| document)
}

impl Reading<'_> {
    fn is_of_this_document(&self, document: &Cell) -> bool {
        self.document.is_none_or(|own| id(document) == Some(own))
    }

    fn nodes(&mut self, tree: Tree) -> Vec<FoundNode> {
        let mut is_whole = tree.is_whole;
        let mut nodes = Vec::new();
        for record in tree.records {
            if !self.is_of_this_document(cell(&record, 1)) {
                continue;
            }
            self.sum = self.sum.with(check_of_node(&record));
            match node_from(&record) {
                Some(node) => nodes.push(node),
                None => is_whole = false,
            }
        }
        if !is_whole {
            self.left_out.push(LeftOut::Paragraphs);
        }
        nodes
    }

    fn annotations(&mut self) -> Vec<Annotation> {
        let tree = annotation_records(&self.source.pages, self.source.root(ANNOTATIONS));
        if !tree.is_whole {
            self.left_out.push(LeftOut::Table(ANNOTATIONS));
        }
        let mut annotations = Vec::new();
        let mut unreadable = 0;
        for record in tree.records {
            if !self.is_of_this_document(cell(&record, 1)) {
                continue;
            }
            self.sum = self.sum.with(check_of_annotation(&record));
            match annotation_from(&record) {
                Some(annotation) => annotations.push(annotation),
                None => unreadable += 1,
            }
        }
        if unreadable > 0 {
            self.left_out.push(LeftOut::Annotations(unreadable));
        }
        annotations
    }

    fn details(&mut self) -> Attributes {
        let tree = self.source.table(DETAILS);
        if !tree.is_whole {
            self.left_out.push(LeftOut::Table(DETAILS));
        }
        let mut details = Vec::new();
        for record in tree.records {
            if !self.is_of_this_document(cell(&record, 0)) {
                continue;
            }
            let check = check_of(DETAILS, &record, 0, DETAIL_COLUMNS);
            self.sum = self.sum.with(check);
            let value = text(cell(&record, 2)).and_then(|value| serde_json::from_str(value).ok());
            match (text(cell(&record, 1)), value) {
                (Some(name), Some(value)) => details.push((name.to_owned(), value)),
                (name, _) => {
                    let name = name.unwrap_or_default().to_owned();
                    self.left_out.push(LeftOut::Detail(name));
                }
            }
        }
        details.into_iter().collect()
    }

    fn settings(&mut self) -> Vec<Setting> {
        let tree = self.source.table(SETTINGS);
        if !tree.is_whole {
            self.left_out.push(LeftOut::Table(SETTINGS));
        }
        let mut settings = Vec::new();
        for record in tree.records {
            let key = text(cell(&record, 1)).unwrap_or_default().to_owned();
            match (cell(&record, 0), text(cell(&record, 2))) {
                (Cell::Blob(scope), Some(value)) if !key.is_empty() => {
                    settings.push((scope.clone(), key, value.to_owned()));
                }
                _ => self.left_out.push(LeftOut::Setting(key)),
            }
        }
        settings
    }

    fn assets(&mut self, document: &Document) -> Vec<Asset> {
        let pages = &self.source.pages;
        let mut tree = pages.tree(self.source.root(ASSETS), Layout::Numbered);
        if !tree.is_whole {
            let others = pages.records_outside(&tree, Layout::Numbered);
            tree.records.extend(others);
        }
        let mut damaged: BTreeSet<String> = assets_used_by(document)
            .into_iter()
            .map(str::to_owned)
            .collect();
        let mut sound = HashSet::new();
        let mut assets = Vec::new();
        for record in tree.records {
            let (Some(name), Some(media_type), Cell::Blob(bytes)) = (
                text(cell(&record, 0)),
                text(cell(&record, 1)),
                cell(&record, 2),
            ) else {
                continue;
            };
            let asset = Asset {
                media_type: media_type.to_owned(),
                bytes: bytes.as_slice().into(),
            };
            if asset.id() != name {
                damaged.insert(name.to_owned());
            } else if sound.insert(name.to_owned()) {
                assets.push(asset);
            }
        }
        let damaged = damaged.into_iter().filter(|name| !sound.contains(name));
        self.left_out.extend(damaged.map(LeftOut::Picture));
        if !tree.is_whole {
            self.left_out.push(LeftOut::Table(ASSETS));
        }
        assets
    }

    fn name_problems(&mut self, document: &Document, problems: &[(Id, Vec<Problem>)]) {
        let numbers = document.blocks().zip(1..);
        let numbers: HashMap<Id, usize> = numbers.map(|(node, number)| (node.id, number)).collect();
        for (id, problems) in problems {
            let first = document
                .blocks_within(*id)
                .next()
                .map_or(*id, |node| node.id);
            let Some(number) = numbers.get(&first).copied() else {
                continue;
            };
            self.left_out
                .extend(problems.iter().map(|problem| match problem {
                    Problem::Formatting => LeftOut::Formatting(number),
                    Problem::Characters => LeftOut::Characters(number),
                    Problem::Part(part) => LeftOut::Attributes { number, part },
                }));
        }
    }
}

fn read(source: &Source) -> Result<Rescued, StoreError> {
    let head = source.head();
    let nodes = node_records(&source.pages, source.root(NODES));
    let own_id = head
        .document
        .or_else(|| most_common_document(&nodes.records));
    let mut reading = Reading {
        source,
        document: head.document.filter(|_| head.others > 0),
        sum: CheckValue::default(),
        left_out: Vec::new(),
    };
    let mut nodes = reading.nodes(nodes);
    let problems: Vec<(Id, Vec<Problem>)> = nodes
        .iter_mut()
        .map(|found| (found.node.id, std::mem::take(&mut found.problems)))
        .filter(|(_, problems)| !problems.is_empty())
        .collect();
    let placed = tree::place(nodes);
    let (Some(own_id), false) = (own_id, placed.nodes.is_empty()) else {
        return Err(no_paragraphs());
    };
    if placed.is_incomplete && !reading.left_out.contains(&LeftOut::Paragraphs) {
        reading.left_out.push(LeftOut::Paragraphs);
    }
    if placed.moved > 0 {
        reading.left_out.push(LeftOut::Moved(placed.moved));
    }
    if head.others > 0 {
        reading.left_out.push(LeftOut::OtherDocuments(head.others));
    }
    let document = Document::from_parts(DocumentParts {
        annotations: reading.annotations(),
        details: reading.details(),
        ..DocumentParts::in_order(own_id, placed.nodes)
    })?;
    reading.name_problems(&document, &problems);
    let assets = reading.assets(&document);
    let settings = reading.settings();
    let is_verified = head.check == Some(reading.sum);
    if !is_verified {
        reading.left_out.push(LeftOut::Unverified);
    }
    let log = source.log(own_id).ok().filter(|_| is_verified);
    let has_log = source.root("log").is_none_or(|root| {
        let tree = source.pages.tree(Some(root), Layout::Numbered);
        !tree.is_whole || !tree.records.is_empty()
    });
    if log.is_none() && has_log {
        reading.left_out.push(LeftOut::History);
    }
    Ok(Rescued {
        document,
        created_ms: head.created_ms,
        assets,
        settings,
        log: log.unwrap_or_default(),
        is_verified,
        left_out: reading.left_out,
    })
}

fn read_best(path: &Path, folder: &Path) -> Result<Rescued, StoreError> {
    let without_journal = || {
        let mut rescued = read(&Source::copy_of(path, folder, false)?)?;
        rescued.left_out.push(LeftOut::Journal);
        Ok(rescued)
    };
    if !rollback_is_harmless(path)? {
        return without_journal();
    }
    let source = Source::copy_of(path, folder, true)?;
    let with_journal = read(&source);
    if !has_journal(path) {
        let mut rescued = with_journal?;
        if expects_a_journal(path)? {
            rescued.left_out.push(LeftOut::Journal);
        }
        return Ok(rescued);
    }
    let journal = source.journal;
    drop(source);
    match with_journal {
        Ok(mut rescued) if journal.fits.unwrap_or(rescued.is_verified) => {
            if journal.is_unreadable {
                rescued.left_out.push(LeftOut::Journal);
            }
            Ok(rescued)
        }
        Err(error) if !is_damage(&error) => Err(error),
        with_journal => without_journal().or(with_journal),
    }
}

pub fn name_for_rescued(path: &Path) -> PathBuf {
    free_name_of_kind(path, RESCUED)
}

fn check_that_nothing_is_there(to: &Path) -> Result<(), StoreError> {
    match if_present(to.metadata())? {
        Some(file) if file.len() > 0 => Err(StoreError::AlreadyExists),
        _ => Ok(()),
    }
}

pub fn rescue_document(
    from: &Path,
    to: &Path,
    work_folder: &Path,
) -> Result<Vec<LeftOut>, StoreError> {
    check_that_nothing_is_there(to)?;
    let chapter_type = chapter_type(from);
    let _claim = Claim::on(from)?.ok_or(StoreError::InUse)?;
    let is_known = match numbers_in_header(from) {
        Ok((id, version)) => check_format(id, version).map(|()| true)?,
        Err(StoreError::NotAnOdistFile) => false,
        Err(error) => return Err(error),
    };
    if let Ok(kind) = chapter_type {
        kind.must_be_text()?;
    }
    let folder = PrivateFolder::within(work_folder)?;
    let rescued = read_best(from, &folder.0).map_err(|error| match is_known {
        false if is_damage(&error) => StoreError::NotAnOdistFile,
        _ => error,
    })?;
    let file = NewFile {
        document: &rescued.document,
        created_ms: rescued.created_ms,
        assets: &rescued.assets,
        settings: &rescued.settings,
        log: &rescued.log,
    };
    DocumentStore::create_with(to, &file)?.close()?;
    Ok(rescued.left_out)
}
