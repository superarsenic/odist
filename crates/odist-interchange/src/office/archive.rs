use crate::ImportError;
use std::io::{Cursor, Read};
use zip::ZipArchive;
use zip::result::ZipError;

const MOST_ENTRIES: usize = 50_000;
const MOST_BYTES_IN_ALL: u64 = 2_000_000_000;

pub struct Archive<'a> {
    zip: ZipArchive<Cursor<&'a [u8]>>,
    room: u64,
}

impl<'a> Archive<'a> {
    pub fn open(bytes: &'a [u8]) -> Result<Self, ImportError> {
        let zip = ZipArchive::new(Cursor::new(bytes)).map_err(|_| ImportError::NotAnOfficeFile)?;
        if zip.len() > MOST_ENTRIES {
            return Err(ImportError::TooLarge);
        }
        Ok(Self {
            zip,
            room: MOST_BYTES_IN_ALL,
        })
    }

    pub fn read(&mut self, name: &str, most: usize) -> Result<Option<Vec<u8>>, ImportError> {
        let most = u64::try_from(most).unwrap_or(u64::MAX).min(self.room);
        let damaged = |_| ImportError::DamagedPart("a part of the file");
        let entry = match self.zip.by_name(name) {
            Ok(entry) => entry,
            Err(ZipError::FileNotFound) => return Ok(None),
            Err(_) => return Err(ImportError::DamagedPart("a part of the file")),
        };
        let mut bytes = Vec::new();
        let read = entry.take(most.saturating_add(1)).read_to_end(&mut bytes);
        let length = u64::try_from(read.map_err(damaged)?).unwrap_or(u64::MAX);
        if length > most {
            return Err(ImportError::TooLarge);
        }
        self.room -= length;
        Ok(Some(bytes))
    }
}
