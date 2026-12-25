use crate::folder::{Folder, assert_all_succeed};
use scribe_store::{
    ProjectFile, SettingChanges, Settings, SettingsKind, StoreError, last_good_settings,
    resolved_path, restore_last_good, set_settings_aside,
};
use serde_json::json;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Barrier;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const KINDS: [SettingsKind; 2] = [SettingsKind::Project, SettingsKind::Preferences];
const PATIENCE: Duration = Duration::from_secs(20);
const SHARED_BY_CHILD: &str = "SCRIBE_PREFERENCES_FOLDER";
const NAME_OF_CHILD: &str = "SCRIBE_PREFERENCES_CHILD";
const CHANGES_OF_CHILD: usize = 40;
const ROUNDS: usize = 20;
const LOOKS: usize = 2000;

struct Computer {
    folder: Folder,
}

impl Computer {
    fn new() -> Self {
        let folder = Folder::new();
        Self { folder }
    }

    fn path(&self) -> PathBuf {
        self.folder.file("Büch settings")
    }

    fn work(&self) -> PathBuf {
        self.folder.file("work")
    }

    fn create(&self, kind: SettingsKind) -> ProjectFile {
        ProjectFile::create(&self.path(), &self.work(), &Settings::new(), kind).unwrap()
    }

    fn open(&self, kind: SettingsKind) -> Result<ProjectFile, StoreError> {
        ProjectFile::open(&self.path(), &self.work(), kind)
    }

    fn set_aside(&self, kind: SettingsKind) -> Result<PathBuf, StoreError> {
        set_settings_aside(&self.path(), &self.work(), kind)
    }
}

fn change(key: &str, value: usize) -> SettingChanges {
    SettingChanges::from([(key.to_owned(), Some(json!(value)))])
}

#[test]
fn each_kind_of_file_names_its_own_format() {
    let names = ["scribe-project", "scribe-preferences"];
    for (kind, name) in KINDS.into_iter().zip(names) {
        let computer = Computer::new();
        computer.create(kind).exchange(&change("a", 1)).unwrap();
        let expected = format!(
            "{{\n  \"format\": \"{name}\",\n  \"version\": 1,\n  \"settings\": {{\n    \"a\": 1\n  }}\n}}\n"
        );
        assert_eq!(fs::read_to_string(computer.path()).unwrap(), expected);
        assert_eq!(computer.open(kind).unwrap().settings()["a"], json!(1));
    }
}

#[test]
fn a_file_of_one_kind_is_never_taken_for_the_other() {
    for (kind, other) in [(KINDS[0], KINDS[1]), (KINDS[1], KINDS[0])] {
        let computer = Computer::new();
        computer.create(kind);
        let mut stale = computer.open(kind).unwrap();
        fs::remove_file(computer.path()).unwrap();
        computer.create(other).exchange(&change("a", 1)).unwrap();
        let text = fs::read_to_string(computer.path()).unwrap();
        let newer = text.replace("\"version\": 1", "\"version\": 9");
        for text in [text, newer] {
            fs::write(computer.path(), &text).unwrap();
            let foreign = Some(StoreError::NotAScribeFile);
            assert_eq!(computer.open(kind).err(), foreign);
            assert_eq!(stale.exchange(&change("b", 2)).err(), foreign);
            assert_eq!(computer.set_aside(kind).err(), foreign);
            let restored = restore_last_good(&computer.path(), &computer.work(), kind);
            assert_eq!(restored.err(), foreign);
            assert_eq!(fs::read_to_string(computer.path()).unwrap(), text);
        }
        let kept = last_good_settings(&computer.path(), &computer.work(), kind);
        assert_eq!(kept.err(), Some(StoreError::NotAScribeFile));
    }
}

#[test]
fn a_file_of_the_other_kind_is_not_replaced_by_a_last_good_version() {
    for (kind, other) in [(KINDS[0], KINDS[1]), (KINDS[1], KINDS[0])] {
        let computer = Computer::new();
        computer.create(kind);
        let elsewhere = Computer::new();
        elsewhere.create(other);
        fs::copy(elsewhere.path(), computer.path()).unwrap();
        let before = fs::read(computer.path()).unwrap();
        let restored = restore_last_good(&computer.path(), &computer.work(), kind);
        assert_eq!(restored.err(), Some(StoreError::NotAScribeFile));
        assert!(fs::read(computer.path()).unwrap() == before);
    }
}

#[test]
fn damaged_settings_are_set_aside_without_a_last_good_version() {
    for kind in KINDS {
        let computer = Computer::new();
        assert_eq!(computer.set_aside(kind), Err(StoreError::Missing));
        let mut names = Vec::new();
        for damaged in ["", "{\"format\": ", "{\"some\": \"json\"}"] {
            fs::write(computer.path(), damaged).unwrap();
            let kept = last_good_settings(&computer.path(), &computer.work(), kind);
            assert_eq!(kept, Ok(None));
            let aside = computer.set_aside(kind).unwrap();
            assert_eq!(fs::read_to_string(&aside).unwrap(), damaged);
            let name = aside.file_name().unwrap().to_str().unwrap();
            assert!(name.contains("damaged"), "{name}");
            assert!(!computer.path().exists());
            names.push(aside);
        }
        names.dedup();
        assert!(names.len() == 3 && names.iter().all(|name| name.exists()));
        computer.create(kind);
    }
}

#[test]
fn sound_and_newer_settings_are_not_set_aside() {
    for kind in KINDS {
        let computer = Computer::new();
        computer.create(kind);
        let sound = fs::read_to_string(computer.path()).unwrap();
        let odd = sound.replace("{}", "{\"odd\": 1e999}");
        let newer = sound.replace("\"version\": 1", "\"version\": 9");
        let cases = [
            (sound, StoreError::AlreadyExists),
            (odd, StoreError::AlreadyExists),
            (newer, StoreError::NewerFormat(9)),
        ];
        for (text, refusal) in cases {
            fs::write(computer.path(), &text).unwrap();
            assert_eq!(computer.set_aside(kind), Err(refusal));
            assert_eq!(fs::read_to_string(computer.path()).unwrap(), text);
        }
    }
}

#[test]
fn programs_that_write_preferences_at_the_same_moment_lose_nothing() {
    let kind = SettingsKind::Preferences;
    if let Some(folder) = std::env::var_os(SHARED_BY_CHILD).map(PathBuf::from) {
        let name = std::env::var(NAME_OF_CHILD).unwrap();
        let path = folder.join("Büch settings");
        let mut file = ProjectFile::open(&path, &folder.join("work"), kind).unwrap();
        for number in 0..CHANGES_OF_CHILD {
            file.exchange(&change(&format!("{name}{number}"), number))
                .unwrap();
        }
        return;
    }
    let computer = Computer::new();
    computer.create(kind);
    let programs = ["one", "two"].map(|name| {
        Command::new(std::env::current_exe().unwrap())
            .arg("--exact")
            .arg("preferences::programs_that_write_preferences_at_the_same_moment_lose_nothing")
            .env(SHARED_BY_CHILD, &computer.folder.0)
            .env(NAME_OF_CHILD, name)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    });
    assert_all_succeed(programs);
    let settings = computer.open(kind).unwrap().settings();
    assert_eq!(settings.len(), 2 * CHANGES_OF_CHILD);
}

#[test]
fn only_the_damaged_file_is_set_aside_while_another_window_writes() {
    let kind = SettingsKind::Preferences;
    for round in 0..ROUNDS {
        let computer = Computer::new();
        computer.create(kind);
        let mut window = computer.open(kind).unwrap();
        fs::write(computer.path(), "damaged").unwrap();
        let start = Barrier::new(3);
        let set_aside = || {
            start.wait();
            computer.set_aside(kind)
        };
        let results = std::thread::scope(|scope| {
            let others = [scope.spawn(set_aside), scope.spawn(set_aside)];
            start.wait();
            let began = Instant::now();
            while window.exchange(&change("a", round)).is_err() {
                assert!(began.elapsed() < PATIENCE, "it never happened");
            }
            others.map(|other| other.join().unwrap())
        });
        let aside: Vec<&PathBuf> = results.iter().flatten().collect();
        assert_eq!(aside.len(), 1, "{results:?}");
        assert_eq!(fs::read_to_string(aside[0]).unwrap(), "damaged");
        let refusals = [StoreError::Missing, StoreError::AlreadyExists];
        let mut refused = results.iter().filter_map(|result| result.as_ref().err());
        assert!(refused.all(|error| refusals.contains(error)), "{results:?}");
        assert_eq!(computer.open(kind).unwrap().settings()["a"], json!(round));
    }
}

#[test]
fn a_path_never_leads_to_the_new_name_of_a_renamed_file() {
    let computer = Computer::new();
    let folder = computer.folder.0.canonicalize().unwrap();
    let path = resolved_path(&folder.join("settings")).unwrap();
    let aside = path.with_file_name("aside");
    let is_done = AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            while !is_done.load(Ordering::Relaxed) {
                fs::write(&path, "a").ok();
                fs::rename(&path, &aside).ok();
            }
        });
        let wrong = (0..LOOKS).filter(|_| {
            let found = resolved_path(&path);
            found.is_ok_and(|found| found != path)
        });
        let wrong = wrong.count();
        is_done.store(true, Ordering::Relaxed);
        assert_eq!(wrong, 0);
    });
}

#[test]
fn a_path_is_resolved_to_the_file_it_means() {
    let computer = Computer::new();
    let folder = resolved_path(&computer.folder.0).unwrap();
    let path = folder.join("Büch.settings");
    let elsewhere = folder.join("none").join("a");
    assert_eq!(resolved_path(&path), Ok(path.clone()));
    assert_eq!(resolved_path(&elsewhere), Ok(elsewhere.clone()));
    fs::write(&path, "").unwrap();
    assert_eq!(resolved_path(&path), Ok(path.clone()));
    let indirect = folder.join("part").join("..").join("Büch.settings");
    fs::create_dir(folder.join("part")).unwrap();
    assert_eq!(resolved_path(&indirect), Ok(path.clone()));
    let shouted = folder.join("BÜCH.SETTINGS");
    let expected = match shouted.exists() {
        true => path,
        false => shouted.clone(),
    };
    assert_eq!(resolved_path(&shouted), Ok(expected));
}

#[cfg(unix)]
#[test]
fn a_link_leads_to_its_file() {
    let computer = Computer::new();
    let folder = resolved_path(&computer.folder.0).unwrap();
    let (path, link) = (folder.join("a"), folder.join("b"));
    fs::write(&path, "").unwrap();
    std::os::unix::fs::symlink(&path, &link).unwrap();
    assert_eq!(resolved_path(&link), Ok(path));
}
