use crate::home::names_home;
use crate::problem::{Problem, at};
use odist_update::{
    DESCRIPTION_NAME, Release, ReleaseFile, SIGNATURE_NAME, SigningKey, Version, sign,
};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;

const CHANGELOG: &str = include_str!("../../CHANGELOG.md");
const NOTES_NAME: &str = "notes.md";
const FILES: [(&str, &str); 5] = [
    ("windows-x86_64", "odist-windows-x86_64.exe"),
    ("linux-x86_64", "odist-linux-x86_64"),
    ("macos-aarch64", "Odist-macos-arm64.zip"),
    ("macos-x86_64", "Odist-macos-x86_64.zip"),
    ("windows-aarch64", "odist-windows-arm64.exe"),
];

pub fn describe_release(key: &Path, folder: &Path, last: &str) -> Result<(), Problem> {
    let key = read_key(key)?;
    let version = env!("CARGO_PKG_VERSION").parse();
    let version: Version = version.map_err(|_| Problem::Output("the version"))?;
    let notes = notes_since(CHANGELOG, &version.to_string(), last).ok_or(Problem::NoNotes)?;
    if let Some(name) = person_in(&notes) {
        return Err(Problem::NamesPerson(name));
    }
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
        if names_home(&content) {
            return Err(Problem::NamesHome(name.to_owned()));
        }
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
        (NOTES_NAME, notes.as_bytes()),
    ] {
        let path = folder.join(name);
        fs::write(&path, content).map_err(at(&path))?;
    }
    println!("Odist {} is signed", release.version);
    Ok(())
}

fn notes_of(changelog: &str, version: &str) -> Option<String> {
    let mut lines = changelog.lines();
    let heading = format!("## {version}");
    lines.find(|line| *line == heading)?;
    let notes: Vec<&str> = lines.take_while(|line| !line.starts_with("## ")).collect();
    let notes = notes.join("\n").trim().to_owned();
    (!notes.is_empty()).then(|| notes + "\n")
}

fn notes_since(changelog: &str, version: &str, last: &str) -> Option<String> {
    let versions: Vec<&str> = changelog
        .lines()
        .filter_map(|line| line.strip_prefix("## "))
        .collect();
    let place = |wanted: &str| versions.iter().position(|version| *version == wanted);
    let new = versions.get(place(version)?..place(last)?)?;
    if let [only] = new {
        return notes_of(changelog, only);
    }
    let sections: Option<Vec<String>> = new
        .iter()
        .map(|version| Some(format!("## {version}\n\n{}", notes_of(changelog, version)?)))
        .collect();
    sections
        .filter(|sections| !sections.is_empty())
        .map(|sections| sections.join("\n"))
}

fn person_in(notes: &str) -> Option<String> {
    notes.lines().find_map(|line| {
        let outside_code = line.split('`').step_by(2);
        outside_code
            .flat_map(|text| text.split('@').skip(1))
            .find_map(|after| {
                let is_part = |letter: &char| letter.is_ascii_alphanumeric() || *letter == '-';
                let name: String = after.chars().take_while(is_part).collect();
                (!name.is_empty()).then(|| format!("@{name}"))
            })
    })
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
    use std::collections::BTreeSet;

    #[test]
    fn the_changelog_describes_the_version_of_today() {
        assert!(notes_of(CHANGELOG, env!("CARGO_PKG_VERSION")).is_some());
    }

    #[test]
    fn nobody_is_mentioned_by_accident() {
        assert_eq!(person_in("Say 20@a. Then\n"), Some("@a".to_owned()));
        assert_eq!(
            person_in("`one` and @two-three"),
            Some("@two-three".to_owned())
        );
        assert_eq!(person_in("`20@a` and @ with a letter, `@b`\n"), None);
        let version = env!("CARGO_PKG_VERSION");
        assert_eq!(
            notes_of(CHANGELOG, version).and_then(|notes| person_in(&notes)),
            None
        );
    }

    #[test]
    fn the_notes_of_a_version_are_only_its_own() {
        let changelog = "# Changelog\n\n## 0.2.0\n\nNew\n- One\n\n## 0.1.1\n\n## 0.1.0\n\nOld\n";
        let notes = |version| notes_of(changelog, version);
        assert_eq!(notes("0.2.0").unwrap(), "New\n- One\n");
        assert_eq!(notes("0.1.0").unwrap(), "Old\n");
        assert_eq!(notes("0.1.1"), None);
        assert_eq!(notes("0.2"), None);
    }

    #[test]
    fn the_notes_of_a_release_cover_every_version_since_the_last_one() {
        let changelog = "# Changelog\n\n## 0.3.0\n\nThree\n\n## 0.2.0\n\nTwo\n\n## 0.1.0\n\nOne\n";
        let notes = |version, last| notes_since(changelog, version, last);
        assert_eq!(
            notes("0.3.0", "0.1.0").unwrap(),
            "## 0.3.0\n\nThree\n\n## 0.2.0\n\nTwo\n"
        );
        assert_eq!(notes("0.3.0", "0.2.0").unwrap(), "Three\n");
        assert_eq!(notes("0.3.0", "0.3.0"), None);
        assert_eq!(notes("0.1.0", "0.3.0"), None);
        assert_eq!(notes("0.3.0", "0.0.9"), None);
    }

    #[test]
    fn every_system_has_a_file_of_its_own_and_this_one_is_among_them() {
        let own = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);
        assert!(FILES.iter().any(|(system, _)| *system == own));
        let names: BTreeSet<_> = FILES.iter().map(|(_, name)| name).collect();
        assert_eq!(names.len(), FILES.len());
    }

    #[test]
    fn a_folder_of_programs_becomes_a_signed_release() {
        let name = format!("odist-release-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(&folder).unwrap();
        let key = folder.join("key");
        fs::write(&key, [1; 32]).unwrap();
        let empty = describe_release(&key, &folder, "0.7.0");
        assert!(matches!(empty, Err(Problem::EmptyRelease)));
        fs::write(folder.join(FILES[1].1), b"program").unwrap();
        describe_release(&key, &folder, "0.7.0").unwrap();
        let read = |name: &str| fs::read(folder.join(name)).unwrap();
        let trusted = read_key(&key).unwrap().verifying_key();
        let release =
            Release::read(&read(DESCRIPTION_NAME), &read(SIGNATURE_NAME), &trusted).unwrap();
        assert_eq!(release.version.to_string(), env!("CARGO_PKG_VERSION"));
        assert_eq!(release.files.len(), 1);
        assert!(!read(NOTES_NAME).is_empty());
        assert_eq!(release.file_for("linux-x86_64").unwrap().size, 7);
        fs::write(&key, b"short").unwrap();
        assert!(describe_release(&key, &folder, "0.7.0").is_err());
        fs::remove_dir_all(&folder).unwrap();
    }
}
