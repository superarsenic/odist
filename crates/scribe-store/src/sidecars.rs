use crate::files::{self, free_name, with_suffix};
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::ops::Range;
use std::path::{Path, PathBuf};

const JOURNAL: &str = "-wal";
const ROLLBACK_JOURNAL: &str = "-journal";
const SIDECARS: [&str; 3] = [JOURNAL, ROLLBACK_JOURNAL, "-shm"];

const ROLLBACK_MAGIC: [u8; 8] = [0xd9, 0xd5, 0x05, 0xf9, 0x20, 0xa1, 0x63, 0xd7];
const PAGE_COUNT_AT: usize = 16;
const SECTOR_SIZE_AT: usize = 20;
const PAGE_SIZE_AT: usize = 24;
const LARGEST_PAGE: usize = 65_536;
const PAGE_NUMBER_LENGTH: usize = 4;
const CHECKSUM_LENGTH: usize = 4;
const FIELDS_OF_A_MODE_CHANGE: [Range<usize>; 3] = [18..20, 24..28, 92..100];

pub(crate) fn journal_of(path: &Path) -> PathBuf {
    with_suffix(path, JOURNAL)
}

fn holds_something(path: &Path) -> bool {
    path.metadata().is_ok_and(|file| file.len() > 0)
}

pub(crate) fn has_journal(path: &Path) -> bool {
    holds_something(&journal_of(path))
}

pub fn files_beside(path: &Path) -> Vec<PathBuf> {
    let sidecars = SIDECARS.iter().map(|suffix| with_suffix(path, suffix));
    sidecars.filter(|sidecar| sidecar.is_file()).collect()
}

pub(crate) fn set_aside(path: &Path) -> io::Result<Vec<PathBuf>> {
    let mut moved = Vec::new();
    for suffix in SIDECARS {
        let sidecar = with_suffix(path, suffix);
        if holds_something(&sidecar) {
            let aside = free_name(&sidecar, "left");
            files::rename(&sidecar, &aside)?;
            moved.push(aside);
        } else {
            files::remove(&sidecar)?;
        }
    }
    Ok(moved)
}

pub(crate) fn place(draft: &Path, path: &Path) -> io::Result<Vec<PathBuf>> {
    let moved = set_aside(path)?;
    files::rename(draft, path)?;
    Ok(moved)
}

pub(crate) fn rollback_is_harmless(path: &Path) -> io::Result<bool> {
    let journal = with_suffix(path, ROLLBACK_JOURNAL);
    if !holds_something(&journal) {
        return Ok(true);
    }
    let file_length = path.metadata()?.len();
    if journal.metadata()?.len() > 4 * LARGEST_PAGE as u64 {
        return Ok(false);
    }
    let journal = fs::read(journal)?;
    let mut page = Vec::new();
    File::open(path)?
        .take(LARGEST_PAGE as u64)
        .read_to_end(&mut page)?;
    Ok(only_changes_the_mode(&journal, &page, file_length).unwrap_or(false))
}

fn only_changes_the_mode(journal: &[u8], start_of_file: &[u8], file_length: u64) -> Option<bool> {
    let number_at = |at: usize| {
        let bytes = journal.get(at..at + 4)?.try_into().ok()?;
        usize::try_from(u32::from_be_bytes(bytes)).ok()
    };
    if journal.first() == Some(&0) {
        return Some(true);
    }
    if !journal.starts_with(&ROLLBACK_MAGIC) {
        return Some(false);
    }
    let page_size = number_at(PAGE_SIZE_AT)?;
    let page_count = number_at(PAGE_COUNT_AT)?;
    if file_length != page_size as u64 * page_count as u64 {
        return Some(false);
    }
    let mut at = number_at(SECTOR_SIZE_AT)?;
    let present = start_of_file.get(..page_size)?;
    while at < journal.len() {
        if number_at(at)? != 1 {
            return Some(false);
        }
        let start = at + PAGE_NUMBER_LENGTH;
        let Some(former) = journal.get(start..start + page_size) else {
            break;
        };
        let is_other = |index: usize| {
            let mut fields = FIELDS_OF_A_MODE_CHANGE.iter();
            !fields.any(|field| field.contains(&index))
        };
        let mut pairs = former.iter().zip(present).enumerate();
        if pairs.any(|(index, (one, other))| one != other && is_other(index)) {
            return Some(false);
        }
        at = start + page_size + CHECKSUM_LENGTH;
    }
    Some(true)
}

pub(crate) struct EmptyJournal(Option<PathBuf>);

impl EmptyJournal {
    pub(crate) fn expected_beside(path: &Path) -> Self {
        let journal = journal_of(path);
        Self((!journal.exists()).then_some(journal))
    }

    pub(crate) fn is_expected(&self) -> bool {
        self.0.is_some()
    }

    pub(crate) fn keep(&mut self) {
        self.0 = None;
    }
}

impl Drop for EmptyJournal {
    fn drop(&mut self) {
        if let Some(journal) = self.0.take().filter(|journal| !holds_something(journal)) {
            fs::remove_file(journal).ok();
        }
    }
}

pub(crate) fn journal_length(path: &Path) -> u64 {
    journal_of(path).metadata().map_or(0, |file| file.len())
}

pub(crate) fn expects_a_journal(path: &Path) -> io::Result<bool> {
    const MODE_AT: u64 = 18;
    const WITH_JOURNAL: u8 = 2;
    let mut file = File::open(path)?;
    file.seek(SeekFrom::Start(MODE_AT))?;
    let mut mode = [0];
    file.read_exact(&mut mode)?;
    Ok(mode == [WITH_JOURNAL])
}
