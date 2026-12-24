use rusqlite::{Connection, params};
use scribe_core::Id;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

pub(crate) const STATE_PAGE: u32 = 2;
const PAGE_SIZE_AT: u64 = 16;
const PAGE_WITH_ONE_ROW: [u8; 5] = [13, 0, 0, 0, 1];
const FIRST_CELL_AT: usize = 8;
const START_OF_ROW: [u8; 6] = [36, 1, 4, 0, 44, 44];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct State {
    pub(crate) base: [u8; 16],
    pub(crate) current: [u8; 16],
}

pub(crate) fn random_mark() -> [u8; 16] {
    Id::generate().to_bytes()
}

impl State {
    pub(crate) fn read(connection: &Connection) -> rusqlite::Result<Self> {
        connection.query_row("SELECT base, current FROM state", [], |row| {
            Ok(Self {
                base: row.get(0)?,
                current: row.get(1)?,
            })
        })
    }

    pub(crate) fn write(self, connection: &Connection) -> rusqlite::Result<()> {
        let query = "INSERT INTO state (only_row, base, current) VALUES (1, ?, ?) \
            ON CONFLICT (only_row) DO UPDATE SET base = excluded.base, current = excluded.current";
        connection
            .prepare_cached(query)?
            .execute(params![self.base, self.current])
            .map(|_| ())
    }

    pub(crate) fn journal_fits(self, with_journal: Self) -> bool {
        self == with_journal || self.current == with_journal.base
    }
}

pub(crate) fn state_in_file(path: &Path) -> io::Result<Option<State>> {
    let mut file = File::open(path)?;
    let mut size = [0; 2];
    file.seek(SeekFrom::Start(PAGE_SIZE_AT))?;
    file.read_exact(&mut size)?;
    let size = match u64::from(u16::from_be_bytes(size)) {
        1 => 65_536,
        size => size,
    };
    file.seek(SeekFrom::Start(u64::from(STATE_PAGE - 1) * size))?;
    let mut page = Vec::new();
    file.take(size).read_to_end(&mut page)?;
    Ok(state_in_page(&page))
}

fn state_in_page(page: &[u8]) -> Option<State> {
    let start = page.get(FIRST_CELL_AT..FIRST_CELL_AT + 2)?;
    let start = usize::from(u16::from_be_bytes(start.try_into().ok()?));
    if !page.starts_with(&PAGE_WITH_ONE_ROW) {
        return None;
    }
    let row = page.get(start..)?.strip_prefix(&START_OF_ROW)?;
    let (base, rest) = row.split_first_chunk()?;
    Some(State {
        base: *base,
        current: *rest.first_chunk()?,
    })
}
