use crate::StoreError;
use crate::database::{Database, reachable};
use crate::files::{self, Fingerprint, draft_beside, free_name_of_kind, if_present, with_suffix};
use crate::schema::check_header;
use crate::sidecars::{has_journal, journal_of, place, rollback_is_harmless, set_aside};
use crate::work_folder_lock::WorkFolderLock;
use sanat_core::Id;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const COPY_SUFFIX: &str = "sana";
const FORMER_COPY_SUFFIX: &str = "scribe";
const ORIGIN_SUFFIX: &str = "origin";
const LOCK_EXTENSION: &str = "copy.lock";
const INCOMING_SUFFIX: &str = ".incoming";
const OUTGOING_SUFFIX: &str = ".outgoing";
pub(crate) const CONFLICT: &str = "conflict";
const NEVER_PUBLISHED: i64 = -1;
const READING_ATTEMPTS: u32 = 3;
const VERBATIM: &str = r"\\?\";
const VERBATIM_SHARE: &str = r"\\?\UNC\";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Publication {
    pub is_written: bool,
    pub conflict_copy: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecoveredFile {
    pub original: PathBuf,
    pub outcome: Result<Publication, StoreError>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Leftover {
    pub published: Option<Publication>,
    pub is_still_unpublished: bool,
    pub damaged_copy: Option<PathBuf>,
}

#[derive(Clone)]
pub(crate) struct WorkingCopy {
    original: PathBuf,
    file: PathBuf,
    origin_file: PathBuf,
    published_log: Option<i64>,
    base: Option<Fingerprint>,
    pending: Option<Fingerprint>,
    conflict: Option<PathBuf>,
    is_protected: bool,
}

pub(crate) struct Outgoing {
    copy: WorkingCopy,
    snapshot: PathBuf,
    end_of_log: i64,
}

pub(crate) struct Sent {
    copy: WorkingCopy,
    outcome: Result<Publication, StoreError>,
}

impl Outgoing {
    pub(crate) fn send(self) -> Sent {
        let mut copy = self.copy.clone();
        let draft = draft_beside(&copy.original);
        let received = copy.receive(&self, &draft);
        fs::remove_file(&self.snapshot).ok();
        if received.is_err() {
            fs::remove_file(&draft).ok();
        }
        Sent {
            copy,
            outcome: received.map_err(not_published),
        }
    }
}

fn not_published(error: StoreError) -> StoreError {
    match error {
        StoreError::NotPublished(_) => error,
        error => StoreError::NotPublished(error.to_string()),
    }
}

fn plain(path: PathBuf) -> PathBuf {
    let Some(text) = path.to_str().filter(|_| cfg!(windows)) else {
        return path;
    };
    if let Some(share) = text.strip_prefix(VERBATIM_SHARE) {
        return format!(r"\\{share}").into();
    }
    let plain = text.strip_prefix(VERBATIM).map(PathBuf::from);
    plain.unwrap_or(path)
}

pub fn resolved_path(path: &Path) -> Result<PathBuf, StoreError> {
    let absolute = std::path::absolute(path)?;
    let present = if_present(path.canonicalize())?.map(plain);
    let (Some(folder), Some(name)) = (absolute.parent(), absolute.file_name()) else {
        return present.ok_or(StoreError::Missing);
    };
    let is_link = path.symlink_metadata().is_ok_and(|file| file.is_symlink());
    if let Some(present) = present.as_ref().filter(|_| is_link) {
        return Ok(present.clone());
    }
    let Some(folder) = if_present(folder.canonicalize())? else {
        return with_present_part_resolved(&absolute);
    };
    let spelled = present.as_deref().and_then(Path::file_name);
    let spelled = spelled.filter(|spelled| is_other_spelling(name, spelled));
    Ok(plain(folder).join(spelled.unwrap_or(name)))
}

fn with_present_part_resolved(absolute: &Path) -> Result<PathBuf, StoreError> {
    for folder in absolute.ancestors().skip(1) {
        if let Some(present) = if_present(folder.canonicalize())? {
            let missing = absolute.strip_prefix(folder).unwrap_or(absolute);
            return Ok(plain(present).join(missing));
        }
    }
    Ok(absolute.to_owned())
}

fn is_other_spelling(name: &OsStr, spelled: &OsStr) -> bool {
    let (name, spelled) = (name.to_string_lossy(), spelled.to_string_lossy());
    let is_short_name = cfg!(windows) && name.contains('~');
    is_short_name || name.to_lowercase() == spelled.to_lowercase()
}

fn fingerprint_with_journal(path: &Path) -> io::Result<Option<Fingerprint>> {
    let Some(file) = if_present(files::fingerprint(path))? else {
        return Ok(None);
    };
    if has_journal(path) {
        let journal = files::fingerprint(&journal_of(path))?;
        return Ok(Some(format!("{file}+{journal}")));
    }
    Ok(Some(file))
}

fn journal_part(fingerprint: Option<&str>) -> Option<&str> {
    Some(fingerprint?.split_once('+')?.1)
}

pub(crate) fn key_of(name: &str) -> String {
    let digest = Sha256::digest(name.as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn lock_of(origin_file: &Path) -> Result<(&Path, String), StoreError> {
    let folder = origin_file.parent().ok_or(StoreError::Missing)?;
    let name = origin_file.with_extension(LOCK_EXTENSION);
    let name = name.file_name().ok_or(StoreError::Missing)?;
    Ok((folder, name.to_string_lossy().into_owned()))
}

fn size_and_time(path: &Path) -> io::Result<Option<(u64, SystemTime)>> {
    let file = if_present(path.metadata())?;
    file.map(|file| Ok((file.len(), file.modified()?)))
        .transpose()
}

fn copy_beside(origin_file: &Path) -> PathBuf {
    let former = origin_file.with_extension(FORMER_COPY_SUFFIX);
    if former.exists() {
        former
    } else {
        origin_file.with_extension(COPY_SUFFIX)
    }
}

impl WorkingCopy {
    pub(crate) fn of(original: &Path, folder: &Path) -> Result<Self, StoreError> {
        let original = resolved_path(original)?;
        let name = original.to_str();
        let name = name.ok_or_else(|| StoreError::Unreachable("its name".to_owned()))?;
        let key = key_of(name);
        let folder = std::path::absolute(folder)?;
        let origin_file = folder.join(format!("{key}.{ORIGIN_SUFFIX}"));
        Ok(Self {
            file: copy_beside(&origin_file),
            origin_file,
            original,
            published_log: None,
            base: None,
            pending: None,
            conflict: None,
            is_protected: false,
        })
    }

    fn stored(origin_file: &Path) -> Option<Self> {
        let entry: Value = serde_json::from_slice(&fs::read(origin_file).ok()?).ok()?;
        let text = |name: &str| match entry.get(name)? {
            Value::Null => Some(None),
            value => Some(Some(value.as_str()?.to_owned())),
        };
        Some(Self {
            original: text("original")??.into(),
            file: copy_beside(origin_file),
            origin_file: origin_file.to_owned(),
            published_log: match entry.get("publishedLog")? {
                Value::Null => None,
                value => Some(value.as_i64()?),
            },
            base: text("base")?,
            pending: text("pending")?,
            conflict: text("conflict")?.map(PathBuf::from),
            is_protected: entry.get("isProtected")?.as_bool()?,
        })
    }

    fn write_origin(&self) -> io::Result<()> {
        let entry = json!({
            "original": self.original.to_str(),
            "publishedLog": self.published_log,
            "base": self.base,
            "pending": self.pending,
            "conflict": self.conflict.as_deref().and_then(Path::to_str),
            "isProtected": self.is_protected,
        });
        files::write_durably(&self.origin_file, entry.to_string().as_bytes())
    }

    pub(crate) fn file(&self) -> &Path {
        &self.file
    }

    pub(crate) fn is_protected(&self) -> bool {
        self.is_protected
    }

    pub(crate) fn lock(&self) -> Result<WorkFolderLock, StoreError> {
        let (folder, name) = lock_of(&self.origin_file)?;
        WorkFolderLock::named(folder, &name)
    }

    pub(crate) fn for_new(self) -> Result<Self, StoreError> {
        let mut copy = self;
        if copy.file.exists() {
            copy.settle_leftover()?;
        }
        let holds_something = copy.original.metadata().is_ok_and(|file| file.len() > 0);
        if holds_something || copy.file.exists() || copy.original.is_dir() {
            return Err(StoreError::AlreadyExists);
        }
        if !copy.original.parent().is_some_and(Path::is_dir) {
            return Err(StoreError::Missing);
        }
        copy.published_log = Some(NEVER_PUBLISHED);
        copy.base = fingerprint_with_journal(&copy.original)?;
        copy.write_origin()?;
        Ok(copy)
    }

    pub(crate) fn prepare(self) -> Result<(Self, Leftover), StoreError> {
        let mut copy = self;
        let mut leftover = Leftover::default();
        if copy.file.exists() {
            let (left, found) = copy.settle_leftover()?;
            leftover = found;
            if let Some(left) = left {
                return Ok((left, leftover));
            }
        }
        check_header(&reachable(&copy.original))?;
        if !rollback_is_harmless(&reachable(&copy.original))? {
            return Err(StoreError::ForeignJournal);
        }
        copy.is_protected = copy.original.metadata()?.permissions().readonly();
        copy.fetch()?;
        Ok((copy, leftover))
    }

    fn settle_leftover(&self) -> Result<(Option<Self>, Leftover), StoreError> {
        let mut leftover = Leftover::default();
        let unknown = || StoreError::Unreadable("where the working copy belongs".to_owned());
        let mut stored = Self::stored(&self.origin_file).ok_or_else(unknown);
        let settled = match &mut stored {
            Ok(left) => left.settle(),
            Err(error) => Err(error.clone()),
        };
        match settled {
            Ok(published) => {
                leftover.published = Some(published).filter(|news| news.is_written);
                Ok((None, leftover))
            }
            Err(StoreError::NotPublished(_)) => {
                leftover.is_still_unpublished = true;
                Ok((stored.ok(), leftover))
            }
            Err(
                StoreError::Unreadable(_) | StoreError::NotASanatFile | StoreError::ForeignJournal,
            ) => {
                leftover.damaged_copy = Some(self.set_aside_damaged()?);
                Ok((None, leftover))
            }
            Err(error) => Err(error),
        }
    }

    fn set_aside_damaged(&self) -> io::Result<PathBuf> {
        let aside = with_suffix(&self.file, &format!(".{}.damaged", Id::generate()));
        if self.origin_file.exists() {
            files::rename(&self.origin_file, &with_suffix(&aside, ".origin.txt"))?;
        }
        if has_journal(&self.file) {
            files::rename(&journal_of(&self.file), &journal_of(&aside))?;
        }
        files::rename(&self.file, &aside)?;
        Ok(aside)
    }

    fn fetch(&mut self) -> Result<(), StoreError> {
        let incoming = with_suffix(&self.file, INCOMING_SUFFIX);
        let journal = journal_of(&self.original);
        set_aside(&self.file)?;
        for _ in 0..READING_ATTEMPTS {
            let state = || -> io::Result<_> {
                Ok((size_and_time(&self.original)?, size_and_time(&journal)?))
            };
            let before = state()?;
            let mut base = files::copy(&self.original, &incoming)?;
            files::remove(&journal_of(&self.file))?;
            if has_journal(&self.original) {
                let copied = files::copy(&journal, &journal_of(&self.file))?;
                base = format!("{base}+{copied}");
            }
            if state()? == before {
                self.base = Some(base);
                self.write_origin()?;
                return Ok(files::rename(&incoming, &self.file)?);
            }
        }
        Err(StoreError::InUse)
    }

    pub(crate) fn opened(&mut self, database: &Database) -> Result<(), StoreError> {
        if self.published_log.is_none() {
            self.published_log = Some(database.end_of_log()?);
            self.write_origin()?;
        }
        Ok(())
    }

    pub(crate) fn has_unpublished_changes(&self, database: &Database) -> Result<bool, StoreError> {
        let end = database.end_of_log()?;
        Ok(self.published_log.is_some_and(|published| published != end))
    }

    pub(crate) fn publish(&mut self, database: &mut Database) -> Result<Publication, StoreError> {
        match self.start_publishing(database)? {
            Some(outgoing) => self.finish_publishing(outgoing.send()),
            None => Ok(Publication::default()),
        }
    }

    pub(crate) fn start_publishing(
        &self,
        database: &mut Database,
    ) -> Result<Option<Outgoing>, StoreError> {
        if !self.has_unpublished_changes(database)? {
            return Ok(None);
        }
        let outgoing = Outgoing {
            end_of_log: database.end_of_log()?,
            snapshot: with_suffix(&self.file, OUTGOING_SUFFIX),
            copy: self.clone(),
        };
        let removed = files::remove(&outgoing.snapshot).map_err(StoreError::from);
        let written = removed.and_then(|()| database.write_whole_copy(&outgoing.snapshot));
        written.map_err(not_published)?;
        Ok(Some(outgoing))
    }

    pub(crate) fn finish_publishing(&mut self, sent: Sent) -> Result<Publication, StoreError> {
        *self = sent.copy;
        sent.outcome
    }

    fn receive(&mut self, outgoing: &Outgoing, draft: &Path) -> Result<Publication, StoreError> {
        let sent = files::copy(&outgoing.snapshot, draft)?;
        if files::fingerprint(draft)? != sent {
            let problem = "the folder changed the file while it was written";
            return Err(StoreError::NotPublished(problem.to_owned()));
        }
        let present = fingerprint_with_journal(&self.original)?;
        let is_known = present.is_none() || present == self.base || present == self.pending;
        let known_journal = journal_part(present.as_deref()).map(str::to_owned);
        let announced = Self {
            pending: Some(sent),
            conflict: match is_known {
                true => self.conflict.clone(),
                false => Some(free_name_of_kind(&self.original, CONFLICT)),
            },
            base: present.filter(|_| is_known).or_else(|| self.base.clone()),
            ..self.clone()
        };
        announced.write_origin()?;
        *self = announced;
        if let Some(conflict) = self.conflict.as_ref().filter(|_| !is_known) {
            self.set_foreign_version_aside(conflict)?;
        }
        for journal in place(draft, &self.original)? {
            if known_journal.is_some() && files::fingerprint(&journal).ok() == known_journal {
                files::remove(&journal).ok();
            }
        }
        self.base = self.pending.take();
        let conflict_copy = self.conflict.take().filter(|conflict| conflict.exists());
        self.published_log = Some(outgoing.end_of_log);
        self.write_origin().ok();
        Ok(Publication {
            is_written: true,
            conflict_copy,
        })
    }

    fn set_foreign_version_aside(&self, conflict: &Path) -> io::Result<()> {
        if has_journal(&self.original) {
            files::copy(&journal_of(&self.original), &journal_of(conflict))?;
        }
        files::rename(&self.original, conflict)
    }

    fn settle(&mut self) -> Result<Publication, StoreError> {
        let mut database = Database::open(&self.file)?;
        let published = self.publish(&mut database);
        database.close()?;
        let published = published?;
        self.remove()?;
        Ok(published)
    }

    pub(crate) fn remove(&self) -> io::Result<()> {
        files::remove(&self.file)?;
        files::remove(&journal_of(&self.file))?;
        files::remove(&with_suffix(&self.file, INCOMING_SUFFIX))?;
        files::remove(&with_suffix(&self.file, OUTGOING_SUFFIX))?;
        files::remove(&self.origin_file)
    }
}

pub fn recover_working_copies(folder: &Path) -> Result<Vec<RecoveredFile>, StoreError> {
    if !folder.is_dir() {
        return Ok(Vec::new());
    }
    let mut recovered = Vec::new();
    for entry in fs::read_dir(folder)? {
        let origin = entry?.path();
        if origin
            .extension()
            .is_none_or(|suffix| suffix != ORIGIN_SUFFIX)
        {
            continue;
        }
        let (folder, name) = lock_of(&origin)?;
        let Some(_lock) = WorkFolderLock::if_free(folder, &name)? else {
            continue;
        };
        if !origin.exists() {
            continue;
        }
        let Some(mut copy) = WorkingCopy::stored(&origin) else {
            let file = copy_beside(&origin);
            if file.exists() {
                let problem = "where the working copy belongs".to_owned();
                recovered.push(RecoveredFile {
                    original: file,
                    outcome: Err(StoreError::Unreadable(problem)),
                });
            }
            continue;
        };
        if !copy.file.exists() {
            copy.remove().ok();
            continue;
        }
        let outcome = copy.settle();
        let is_quiet = match &outcome {
            Ok(published) => !published.is_written,
            Err(error) => *error == StoreError::InUse,
        };
        if !is_quiet {
            recovered.push(RecoveredFile {
                original: copy.original,
                outcome,
            });
        }
    }
    Ok(recovered)
}

pub fn discard_working_copy(original: &Path, folder: &Path) -> Result<(), StoreError> {
    if !folder.is_dir() {
        return Ok(());
    }
    let copy = WorkingCopy::of(original, folder)?;
    let _lock = copy.lock()?;
    if copy.file.exists() && Database::open(&copy.file).err() == Some(StoreError::InUse) {
        return Err(StoreError::InUse);
    }
    Ok(copy.remove()?)
}
