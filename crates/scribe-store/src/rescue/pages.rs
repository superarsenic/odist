use std::collections::HashSet;

const DEFAULT_PAGE_SIZE: usize = 4096;
const SMALLEST_PAGE: usize = 512;
const LARGEST_PAGE: usize = 65_536;
const PAGE_SIZE_AT: usize = 16;
const RESERVED_AT: usize = 20;
const FIRST_FREE_PAGE_AT: usize = 32;
const FILE_HEADER_LENGTH: usize = 100;
const PAGE_NUMBER_LENGTH: usize = 4;
const LONGEST_VARINT: usize = 9;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Cell {
    Null,
    Integer(i64),
    Real,
    Text(Vec<u8>),
    Blob(Vec<u8>),
}

pub(super) type Record = Vec<Cell>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Layout {
    Keyed,
    Numbered,
}

struct PageKind {
    layout: Layout,
    is_leaf: bool,
}

impl PageKind {
    fn of(byte: u8) -> Option<Self> {
        let (layout, is_leaf) = match byte {
            2 => (Layout::Keyed, false),
            5 => (Layout::Numbered, false),
            10 => (Layout::Keyed, true),
            13 => (Layout::Numbered, true),
            _ => return None,
        };
        Some(Self { layout, is_leaf })
    }

    fn header_length(&self) -> usize {
        if self.is_leaf { 8 } else { 12 }
    }

    fn holds_records(&self) -> bool {
        self.is_leaf || self.layout == Layout::Keyed
    }
}

#[derive(Default)]
struct PageContent {
    children: Vec<usize>,
    records: Vec<Record>,
    is_whole: bool,
}

#[derive(Default)]
pub(super) struct Tree {
    pub(super) records: Vec<Record>,
    pub(super) is_whole: bool,
    visited: HashSet<usize>,
}

pub(super) struct Pages {
    bytes: Vec<u8>,
    size: usize,
    usable: usize,
}

fn number_at(bytes: &[u8], at: usize, length: usize) -> Option<usize> {
    let bytes = bytes.get(at..at.checked_add(length)?)?.iter();
    Some(bytes.fold(0, |number, byte| number << u8::BITS | usize::from(*byte)))
}

fn varint(bytes: &[u8], at: &mut usize) -> Option<i64> {
    let mut number = 0_u64;
    for index in 0..LONGEST_VARINT {
        let byte = *bytes.get(*at)?;
        *at += 1;
        if index + 1 == LONGEST_VARINT {
            number = number << 8 | u64::from(byte);
            break;
        }
        number = number << 7 | u64::from(byte & 0x7f);
        if byte & 0x80 == 0 {
            break;
        }
    }
    Some(number.cast_signed())
}

fn length(bytes: &[u8], at: &mut usize) -> Option<usize> {
    usize::try_from(varint(bytes, at)?).ok()
}

fn integer(bytes: &[u8]) -> i64 {
    let is_negative = bytes.first().is_some_and(|first| first & 0x80 != 0);
    let start = if is_negative { -1 } else { 0 };
    let mut bytes = bytes.iter();
    bytes
        .try_fold(start, |number: i64, byte| {
            Some(number << u8::BITS | i64::from(*byte))
        })
        .unwrap_or_default()
}

fn record_from(payload: &[u8]) -> Option<Record> {
    let mut at = 0;
    let header_length = length(payload, &mut at)?;
    let header = payload.get(..header_length)?;
    let mut rest = payload.get(header_length..)?;
    let mut record = Record::new();
    while at < header_length {
        let kind = length(header, &mut at)?;
        let size = match kind {
            0 | 8 | 9 => 0,
            1..=4 => kind,
            5 => 6,
            6 | 7 => 8,
            10 | 11 => return None,
            _ => (kind - 12) / 2,
        };
        let (value, after) = rest.split_at_checked(size)?;
        rest = after;
        record.push(match kind {
            0 => Cell::Null,
            1..=6 => Cell::Integer(integer(value)),
            7 => Cell::Real,
            8 => Cell::Integer(0),
            9 => Cell::Integer(1),
            _ if kind % 2 == 0 => Cell::Blob(value.to_vec()),
            _ => Cell::Text(value.to_vec()),
        });
    }
    rest.is_empty().then_some(record)
}

impl Pages {
    pub(super) fn of(bytes: Vec<u8>) -> Self {
        let stated = match number_at(&bytes, PAGE_SIZE_AT, 2) {
            Some(1) => LARGEST_PAGE,
            stated => stated.unwrap_or_default(),
        };
        let is_possible =
            stated.is_power_of_two() && (SMALLEST_PAGE..=LARGEST_PAGE).contains(&stated);
        let size = if is_possible {
            stated
        } else {
            DEFAULT_PAGE_SIZE
        };
        let reserved = number_at(&bytes, RESERVED_AT, 1).filter(|_| is_possible);
        Self {
            usable: size - reserved.unwrap_or_default(),
            bytes,
            size,
        }
    }

    fn page(&self, number: usize) -> Option<&[u8]> {
        let start = number.checked_sub(1)?.checked_mul(self.size)?;
        self.bytes.get(start..)?.get(..self.usable)
    }

    fn numbers(&self) -> std::ops::RangeInclusive<usize> {
        1..=self.bytes.len() / self.size
    }

    fn payload(&self, page: &[u8], start: usize, length: usize, layout: Layout) -> Option<Vec<u8>> {
        if length > self.bytes.len() {
            return None;
        }
        let smallest = (self.usable - 12) * 32 / 255 - 23;
        let largest = match layout {
            Layout::Numbered => self.usable - 35,
            Layout::Keyed => (self.usable - 12) * 64 / 255 - 23,
        };
        if length <= largest {
            return page
                .get(start..start.checked_add(length)?)
                .map(<[u8]>::to_vec);
        }
        let on_other_pages = self.usable - PAGE_NUMBER_LENGTH;
        let fitting = smallest + (length - smallest) % on_other_pages;
        let here = if fitting <= largest {
            fitting
        } else {
            smallest
        };
        let mut payload = page.get(start..start.checked_add(here)?)?.to_vec();
        let mut next = number_at(page, start + here, PAGE_NUMBER_LENGTH)?;
        while payload.len() < length {
            let page = self.page(next)?;
            let wanted = (length - payload.len()).min(on_other_pages);
            payload.extend(page.get(PAGE_NUMBER_LENGTH..PAGE_NUMBER_LENGTH + wanted)?);
            next = number_at(page, 0, PAGE_NUMBER_LENGTH)?;
        }
        Some(payload)
    }

    fn content(&self, number: usize, layout: Layout) -> PageContent {
        self.content_of_page(number, layout).unwrap_or_default()
    }

    fn content_of_page(&self, number: usize, layout: Layout) -> Option<PageContent> {
        let page = self.page(number)?;
        let start = if number == 1 { FILE_HEADER_LENGTH } else { 0 };
        let kind = PageKind::of(*page.get(start)?).filter(|kind| kind.layout == layout)?;
        let count = number_at(page, start + 3, 2)?;
        let cells = start + kind.header_length();
        let mut content = PageContent {
            is_whole: true,
            ..PageContent::default()
        };
        for index in 0..count {
            let Some(cell) = number_at(page, cells + 2 * index, 2) else {
                content.is_whole = false;
                break;
            };
            let mut at = cell;
            if !kind.is_leaf {
                content
                    .children
                    .extend(number_at(page, at, PAGE_NUMBER_LENGTH));
                at += PAGE_NUMBER_LENGTH;
            }
            if !kind.holds_records() {
                continue;
            }
            let is_in_place = cell >= cells + 2 * count;
            let record = || {
                let length = length(page, &mut at)?;
                if layout == Layout::Numbered {
                    varint(page, &mut at)?;
                }
                record_from(&self.payload(page, at, length, layout)?)
            };
            match is_in_place.then(record).flatten() {
                Some(record) => content.records.push(record),
                None => content.is_whole = false,
            }
        }
        if !kind.is_leaf {
            content
                .children
                .push(number_at(page, start + 8, PAGE_NUMBER_LENGTH)?);
        }
        Some(content)
    }

    pub(super) fn tree(&self, root: Option<usize>, layout: Layout) -> Tree {
        let mut tree = Tree {
            is_whole: root.is_some(),
            ..Tree::default()
        };
        let mut open = Vec::from_iter(root);
        while let Some(number) = open.pop() {
            if !tree.visited.insert(number) {
                tree.is_whole = false;
                continue;
            }
            let content = self.content(number, layout);
            tree.is_whole &= content.is_whole;
            tree.records.extend(content.records);
            open.extend(content.children);
        }
        tree
    }

    fn free_pages(&self) -> HashSet<usize> {
        let mut free = HashSet::new();
        let mut next = number_at(&self.bytes, FIRST_FREE_PAGE_AT, PAGE_NUMBER_LENGTH);
        while let Some((number, page)) = next.and_then(|next| Some((next, self.page(next)?))) {
            if !free.insert(number) {
                break;
            }
            let count = number_at(page, PAGE_NUMBER_LENGTH, PAGE_NUMBER_LENGTH).unwrap_or_default();
            let leaves = page
                .as_chunks::<PAGE_NUMBER_LENGTH>()
                .0
                .iter()
                .skip(2)
                .take(count);
            free.extend(leaves.filter_map(|leaf| number_at(leaf, 0, PAGE_NUMBER_LENGTH)));
            next = number_at(page, 0, PAGE_NUMBER_LENGTH);
        }
        free
    }

    pub(super) fn records_outside(&self, tree: &Tree, layout: Layout) -> Vec<Record> {
        let free = self.free_pages();
        let lost = self.numbers();
        let lost = lost.filter(|number| !free.contains(number) && !tree.visited.contains(number));
        lost.flat_map(|number| self.content(number, layout).records)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{Cell, Layout, Pages};
    use rusqlite::{Connection, params};
    use scribe_core::Id;

    fn number(value: &[Cell]) -> i64 {
        match value.first() {
            Some(Cell::Integer(number)) => *number,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn every_record_of_a_database_is_found_as_it_was_written() {
        let path = std::env::temp_dir().join(format!("scribe-pages-{}", Id::generate()));
        for (page_size, longest) in [(512, 3000), (4096, 30_000), (65_536, 200_000)] {
            let connection = Connection::open(&path).unwrap();
            let setup = format!(
                "PRAGMA page_size = {page_size};
                 CREATE TABLE keyed (a INTEGER PRIMARY KEY, b, c, d, e) WITHOUT ROWID;
                 CREATE TABLE numbered (a, b, c, d, e);"
            );
            connection.execute_batch(&setup).unwrap();
            connection.execute_batch("BEGIN").unwrap();
            let numbers = [
                0,
                1,
                -1,
                127,
                -128,
                40_000,
                -9_000_000,
                1 << 40,
                i64::MIN,
                i64::MAX,
            ];
            let mut written = Vec::new();
            for index in 0..600_usize {
                let text = "ä".repeat(index * 7 % 90);
                let blob = vec![
                    7_u8;
                    if index % 40 == 0 {
                        longest - index
                    } else {
                        index % 50
                    }
                ];
                let other = numbers[index % numbers.len()];
                let index = i64::try_from(index).unwrap();
                for table in ["keyed", "numbered"] {
                    let insert = format!("INSERT INTO {table} VALUES (?, ?, ?, NULL, ?)");
                    let values = params![index, text, blob, other];
                    connection.execute(&insert, values).unwrap();
                }
                written.push(vec![
                    Cell::Integer(index),
                    Cell::Text(text.into_bytes()),
                    Cell::Blob(blob),
                    Cell::Null,
                    Cell::Integer(other),
                ]);
            }
            connection.execute_batch("COMMIT").unwrap();
            let query = "SELECT rootpage FROM sqlite_schema WHERE name = ?";
            let roots = ["keyed", "numbered"].map(|name| {
                let root: u32 = connection
                    .query_row(query, [name], |row| row.get(0))
                    .unwrap();
                root as usize
            });
            drop(connection);
            let pages = Pages::of(std::fs::read(&path).unwrap());
            std::fs::remove_file(&path).unwrap();
            for (root, layout) in roots.into_iter().zip([Layout::Keyed, Layout::Numbered]) {
                let mut tree = pages.tree(Some(root), layout);
                assert!(tree.is_whole);
                tree.records.sort_by_key(|record| number(record));
                assert!(tree.records == written, "pages of {page_size} bytes");
                let mut all = pages.records_outside(&pages.tree(None, layout), layout);
                all.retain(|record| record.len() == written[0].len());
                all.retain(|record| matches!(record[0], Cell::Integer(_)));
                all.sort_by_key(|record| number(record));
                assert!(all == written, "without the root, {page_size} bytes");
            }
        }
    }
}
