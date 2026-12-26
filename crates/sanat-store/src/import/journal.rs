use crate::files::with_suffix;
use crate::sidecars::{has_journal, journal_of};
use std::fs;
use std::io;
use std::path::Path;

const ROLLBACK_JOURNAL: &str = "-journal";
const HEADER_LENGTH: usize = 32;
const MAGIC: [[u8; 4]; 2] = [[0x37, 0x7f, 0x06, 0x82], [0x37, 0x7f, 0x06, 0x83]];
const PAGE_SIZE_AT: usize = 8;
const SALT_IN_HEADER: std::ops::Range<usize> = 16..24;
const FRAME_HEADER_LENGTH: usize = 24;
const SALT_IN_FRAME: std::ops::Range<usize> = 8..16;

pub(super) fn may_be_set_aside(path: &Path) -> bool {
    let rollback = with_suffix(path, ROLLBACK_JOURNAL).metadata();
    has_journal(path) && !rollback.is_ok_and(|file| file.len() > 0)
}

fn written_pages(journal: &[u8]) -> Option<usize> {
    let magic = journal.first_chunk()?;
    let size = journal.get(PAGE_SIZE_AT..PAGE_SIZE_AT + 4)?;
    let size = usize::try_from(u32::from_be_bytes(size.try_into().ok()?)).ok()?;
    let salt = journal.get(SALT_IN_HEADER)?;
    let frames = journal.get(HEADER_LENGTH..)?;
    if !MAGIC.contains(magic) {
        return None;
    }
    let holds_frames = !frames.is_empty();
    let frames = frames.chunks(size.checked_add(FRAME_HEADER_LENGTH)?);
    let current = frames.take_while(|frame| frame.get(SALT_IN_FRAME) == Some(salt));
    let count = current.count();
    (count > 0 || !holds_frames).then_some(count)
}

pub(super) fn holds_more_than(path: &Path, readable_pages: usize) -> io::Result<bool> {
    if !has_journal(path) {
        return Ok(false);
    }
    let written = written_pages(&fs::read(journal_of(path))?);
    Ok(written.is_none_or(|pages| pages > readable_pages))
}
