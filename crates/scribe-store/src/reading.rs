use crate::StoreError;
use crate::claim::ReadingClaim;
use crate::database::{distrust_contents, reachable};
use crate::loading::load;
use crate::schema::check_header;
use rusqlite::{Connection, OpenFlags};
use scribe_core::Document;
use std::path::Path;

const PLAIN_IN_ADDRESSES: &[u8] = b"/\\:.-_~";

pub fn read_document(path: &Path) -> Result<Document, StoreError> {
    let path = &reachable(path);
    if path.is_dir() {
        return Err(StoreError::NotAScribeFile);
    }
    let _claim = ReadingClaim::on(path)?.ok_or(StoreError::InUse)?;
    check_header(path)?;
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY
        | OpenFlags::SQLITE_OPEN_URI
        | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let connection = Connection::open_with_flags(address_without_locks(path)?, flags)?;
    distrust_contents(&connection)?;
    Ok(load(&connection)?.document)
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
