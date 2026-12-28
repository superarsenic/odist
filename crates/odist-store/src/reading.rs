use crate::chapter_type::ChapterType;
use crate::claim::ReadingClaim;
use crate::database::{distrust_contents, reachable};
use crate::loading::{asset_in, load};
use crate::schema::check_header;
use crate::{StoreError, log};
use odist_core::Document;
use odist_interchange::{Assets, assets_used_by};
use rusqlite::{Connection, OpenFlags};
use std::path::Path;

const PLAIN_IN_ADDRESSES: &[u8] = b"/\\:.-_~";

pub fn read_document(path: &Path) -> Result<Document, StoreError> {
    read(path, |connection, document| {
        log::head(connection, document.id())?;
        Ok(document)
    })
}

pub fn read_with_pictures(path: &Path) -> Result<(Document, Assets), StoreError> {
    read(path, |connection, document| {
        let mut pictures = Assets::new();
        for id in assets_used_by(&document) {
            if let Ok(Some(picture)) = asset_in(connection, id) {
                pictures.insert(id.to_owned(), picture);
            }
        }
        Ok((document, pictures))
    })
}

fn read<R>(
    path: &Path,
    take: impl FnOnce(&Connection, Document) -> Result<R, StoreError>,
) -> Result<R, StoreError> {
    with_closed_file(path, |connection| {
        ChapterType::in_file(connection)?.must_be_text()?;
        take(connection, load(connection)?.document)
    })
}

pub(crate) fn with_closed_file<R>(
    path: &Path,
    take: impl FnOnce(&Connection) -> Result<R, StoreError>,
) -> Result<R, StoreError> {
    let path = &reachable(path);
    if path.is_dir() {
        return Err(StoreError::NotAnOdistFile);
    }
    let _claim = ReadingClaim::on(path)?.ok_or(StoreError::InUse)?;
    check_header(path)?;
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY
        | OpenFlags::SQLITE_OPEN_URI
        | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let connection = Connection::open_with_flags(address_without_locks(path)?, flags)?;
    distrust_contents(&connection)?;
    take(&connection)
}

fn address_without_locks(path: &Path) -> Result<String, StoreError> {
    let unnamed = || StoreError::Unreachable("its name".to_owned());
    let path = path.to_str().ok_or_else(unnamed)?;
    let mut address = String::from("file:");
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || PLAIN_IN_ADDRESSES.contains(&byte) {
            address.push(char::from(byte));
        } else {
            address.push_str(&format!("%{byte:02X}"));
        }
    }
    address.push_str("?immutable=1");
    Ok(address)
}
