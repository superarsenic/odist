use crate::error::UpdateError;
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use semver::Version;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

pub const MAX_DESCRIPTION_BYTES: usize = 64 * 1024;
const MAX_FILE_BYTES: u64 = 1 << 30;
const HASH_BYTES: usize = 32;
const PURPOSE: &[u8] = b"sanat release 1\n";
const NAME_CHARACTERS: &str = "-_.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseFile {
    pub name: String,
    pub size: u64,
    pub hash: [u8; HASH_BYTES],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    pub files: BTreeMap<String, ReleaseFile>,
}

pub fn this_system() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

fn signed_bytes(description: &[u8]) -> Vec<u8> {
    [PURPOSE, description].concat()
}

pub fn sign(description: &[u8], key: &SigningKey) -> Signature {
    key.sign(&signed_bytes(description))
}

impl Release {
    pub fn read(
        description: &[u8],
        signature: &[u8],
        key: &VerifyingKey,
    ) -> Result<Self, UpdateError> {
        let signature = Signature::from_slice(signature).map_err(|_| UpdateError::NotSigned)?;
        key.verify_strict(&signed_bytes(description), &signature)
            .map_err(|_| UpdateError::NotSigned)?;
        if description.len() > MAX_DESCRIPTION_BYTES {
            return Err(UpdateError::Unreadable);
        }
        let content = serde_json::from_slice(description).ok();
        content.and_then(read).ok_or(UpdateError::Unreadable)
    }

    pub fn write(&self) -> String {
        let files = self.files.iter().map(|(system, file)| {
            let about = json!({
                "name": file.name,
                "size": file.size,
                "sha256": written_hash(&file.hash),
            });
            (system.clone(), about)
        });
        let files: Map<String, Value> = files.collect();
        json!({ "version": self.version.to_string(), "files": files }).to_string()
    }

    pub fn is_newer_than(&self, version: &Version) -> bool {
        self.version.cmp_precedence(version).is_gt()
    }

    pub fn file_for(&self, system: &str) -> Result<&ReleaseFile, UpdateError> {
        self.files.get(system).ok_or(UpdateError::NoProgram)
    }
}

fn read(content: Value) -> Option<Release> {
    let version = content.get("version")?.as_str()?.parse().ok()?;
    let files = content.get("files")?.as_object()?.iter();
    let files = files.map(|(system, about)| Some((system.clone(), read_file(about)?)));
    Some(Release {
        version,
        files: files.collect::<Option<_>>()?,
    })
}

fn read_file(about: &Value) -> Option<ReleaseFile> {
    let name = about.get("name")?.as_str()?;
    let size = about.get("size")?.as_u64()?;
    let hash = read_hash(about.get("sha256")?.as_str()?)?;
    let is_usable = is_plain_name(name) && size <= MAX_FILE_BYTES;
    is_usable.then(|| ReleaseFile {
        name: name.to_owned(),
        size,
        hash,
    })
}

fn is_plain_name(name: &str) -> bool {
    let is_allowed =
        |letter: char| letter.is_ascii_alphanumeric() || NAME_CHARACTERS.contains(letter);
    !name.is_empty() && !name.starts_with('.') && name.chars().all(is_allowed)
}

fn written_hash(hash: &[u8]) -> String {
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn read_hash(text: &str) -> Option<[u8; HASH_BYTES]> {
    let digits: Option<Vec<u8>> = text
        .chars()
        .map(|digit| Some(digit.to_digit(16)? as u8))
        .collect();
    let bytes: Vec<u8> = digits?
        .chunks(2)
        .map(|pair| pair.iter().fold(0, |byte, digit| byte << 4 | digit))
        .collect();
    (text.len() == 2 * HASH_BYTES)
        .then_some(bytes)?
        .try_into()
        .ok()
}
