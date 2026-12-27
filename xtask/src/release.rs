use crate::problem::{Problem, at};
use odist_update::{
    DESCRIPTION_NAME, Release, ReleaseFile, SIGNATURE_NAME, SigningKey, Version, sign,
};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;

const FILES: [(&str, &str); 3] = [
    ("windows-x86_64", "odist-windows-x86_64.exe"),
    ("linux-x86_64", "odist-linux-x86_64"),
    ("macos-aarch64", "Odist-macos-arm64.zip"),
];

pub fn describe_release(key: &Path, folder: &Path) -> Result<(), Problem> {
    let key = read_key(key)?;
    let version = env!("CARGO_PKG_VERSION").parse();
    let version: Version = version.map_err(|_| Problem::Output("the version"))?;
    let mut release = Release {
        version,
        files: [].into(),
    };
    for (system, name) in FILES {
        let path = folder.join(name);
        if !path.is_file() {
            println!("without {name}");
            continue;
        }
        let content = fs::read(&path).map_err(at(&path))?;
        let file = ReleaseFile {
            name: name.to_owned(),
            size: content.len() as u64,
            hash: Sha256::digest(&content).into(),
        };
        release.files.insert(system.to_owned(), file);
    }
    if release.files.is_empty() {
        return Err(Problem::EmptyRelease);
    }
    let description = release.write().into_bytes();
    let signature = sign(&description, &key).to_bytes();
    for (name, content) in [
        (DESCRIPTION_NAME, &description[..]),
        (SIGNATURE_NAME, &signature),
    ] {
        let path = folder.join(name);
        fs::write(&path, content).map_err(at(&path))?;
    }
    println!("Odist {} is signed", release.version);
    Ok(())
}

pub fn show_public_key(key: &Path) -> Result<(), Problem> {
    println!("{:?}", read_key(key)?.verifying_key().to_bytes());
    Ok(())
}

fn read_key(path: &Path) -> Result<SigningKey, Problem> {
    let bytes = fs::read(path).map_err(at(path))?;
    let bytes = bytes.try_into().map_err(|_| Problem::Output("the key"))?;
    Ok(SigningKey::from_bytes(&bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_of_programs_becomes_a_signed_release() {
        let name = format!("odist-release-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(&folder).unwrap();
        let key = folder.join("key");
        fs::write(&key, [1; 32]).unwrap();
        let empty = describe_release(&key, &folder);
        assert!(matches!(empty, Err(Problem::EmptyRelease)));
        fs::write(folder.join(FILES[1].1), b"program").unwrap();
        describe_release(&key, &folder).unwrap();
        let read = |name: &str| fs::read(folder.join(name)).unwrap();
        let trusted = read_key(&key).unwrap().verifying_key();
        let release =
            Release::read(&read(DESCRIPTION_NAME), &read(SIGNATURE_NAME), &trusted).unwrap();
        assert_eq!(release.version.to_string(), env!("CARGO_PKG_VERSION"));
        assert_eq!(release.files.len(), 1);
        assert_eq!(release.file_for("linux-x86_64").unwrap().size, 7);
        fs::write(&key, b"short").unwrap();
        assert!(describe_release(&key, &folder).is_err());
        fs::remove_dir_all(&folder).unwrap();
    }
}
