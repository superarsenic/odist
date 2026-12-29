use crate::folder::Folder;
use odist_store::{Settings, SettingsKind, StoreError};
use odist_workspace::{ChangedElsewhere, ComputerSettings, PreferencesNotice, Switch};
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Barrier;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(20);
const SHARED_BY_CHILD: &str = "ODIST_COMPUTER_FOLDER";
const NUMBER_OF_CHILD: &str = "ODIST_COMPUTER_CHILD";
const PROJECTS_OF_CHILD: usize = 20;
const WINDOWS: usize = 4;

pub struct Computer(pub Folder);

impl Computer {
    pub fn new() -> Self {
        Self(Folder::new())
    }

    pub fn data(&self) -> PathBuf {
        self.0.path().join("Dätä").join("odist")
    }

    fn file(&self) -> PathBuf {
        self.data().join("preferences.json")
    }

    pub fn open(&self) -> (ComputerSettings, Option<PreferencesNotice>) {
        ComputerSettings::open(&self.data(), &self.data().join("work"), || {})
    }

    pub fn window(&self) -> ComputerSettings {
        let (settings, notice) = self.open();
        assert_eq!(notice, None);
        settings
    }

    fn text(&self) -> String {
        fs::read_to_string(self.file()).unwrap()
    }

    fn write(&self, text: &str) {
        fs::create_dir_all(self.data()).unwrap();
        fs::write(self.file(), text).unwrap();
    }

    fn with_vim(&self) {
        let window = self.window();
        window.turn(Switch::Vim, true);
        window.close().unwrap();
    }

    fn damaged_files(&self) -> Vec<PathBuf> {
        let entries = fs::read_dir(self.data()).unwrap();
        let paths = entries.map(|entry| entry.unwrap().path());
        paths
            .filter(|path| path.to_string_lossy().contains("damaged"))
            .collect()
    }
}

fn eventually(what: &str, mut happens: impl FnMut() -> bool) {
    let start = Instant::now();
    while !happens() {
        assert!(start.elapsed() < PATIENCE, "{what} never happened");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn the_first_start_has_defaults_and_a_change_lasts() {
    let computer = Computer::new();
    let window = computer.window();
    assert!(!window.is_on(Switch::Vim));
    assert_eq!(window.problem(), None);
    window.turn(Switch::Vim, true);
    assert!(window.is_on(Switch::Vim));
    window.close().unwrap();
    assert!(computer.window().is_on(Switch::Vim));
    let content: Value = serde_json::from_str(&computer.text()).unwrap();
    assert_eq!(content["format"], "odist-preferences");
    assert_eq!(content["settings"], json!({"editor/vimEnabled": true}));
}

#[test]
fn two_windows_keep_each_others_changes_and_learn_of_them() {
    let computer = Computer::new();
    let (one, other) = (computer.window(), computer.window());
    one.turn(Switch::Vim, true);
    other.turn(Switch::LineNumbers, false);
    other.remember_project(computer.0.path());
    one.close().unwrap();
    other.read_again();
    let mut changed = ChangedElsewhere::default();
    eventually("the other window's change", || {
        changed.preferences |= other.take_changed_elsewhere().preferences;
        changed.preferences
    });
    assert!(other.is_on(Switch::Vim) && !other.is_on(Switch::LineNumbers));
    other.close().unwrap();
    let last = computer.window();
    assert!(last.is_on(Switch::Vim) && !last.is_on(Switch::LineNumbers));
    assert_eq!(last.recent_projects().len(), 1);
}

#[test]
fn a_window_learns_what_kind_of_thing_changed_elsewhere() {
    let computer = Computer::new();
    let watching = computer.window();
    let other = computer.window();
    other.remember_project(computer.0.path());
    other.close().unwrap();
    watching.read_again();
    let recent = ChangedElsewhere {
        preferences: false,
        recent_projects: true,
    };
    eventually("the change", || watching.take_changed_elsewhere() == recent);
    assert_eq!(
        watching.take_changed_elsewhere(),
        ChangedElsewhere::default()
    );
}

#[test]
fn programs_that_change_settings_at_the_same_moment_lose_nothing() {
    if let Some(folder) = std::env::var_os(SHARED_BY_CHILD).map(PathBuf::from) {
        let number: usize = std::env::var(NUMBER_OF_CHILD).unwrap().parse().unwrap();
        for project in 0..PROJECTS_OF_CHILD {
            let (window, notice) = ComputerSettings::open(&folder, &folder.join("work"), || {});
            assert_eq!(notice, None);
            window.remember_project(&folder.join(format!("{number} {project}")));
            window.turn(Switch::ALL[number], !window.is_on(Switch::ALL[number]));
            window.close().unwrap();
        }
        return;
    }
    let computer = Computer::new();
    let programs: Vec<_> = (0..2)
        .map(|number| {
            Command::new(std::env::current_exe().unwrap())
                .arg("--exact")
                .arg("computer_settings::programs_that_change_settings_at_the_same_moment_lose_nothing")
                .env(SHARED_BY_CHILD, computer.data())
                .env(NUMBER_OF_CHILD, number.to_string())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    for program in programs {
        let output = program.wait_with_output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stdout)
        );
    }
    let content: Value = serde_json::from_str(&computer.text()).unwrap();
    let settings: Settings = serde_json::from_value(content["settings"].clone()).unwrap();
    let recent = settings
        .keys()
        .filter(|key| key.starts_with("recentProject/"));
    assert_eq!(recent.count(), 2 * PROJECTS_OF_CHILD);
    assert_eq!(settings.len(), 2 * PROJECTS_OF_CHILD + 2);
}

#[test]
fn damaged_preferences_come_back_as_they_last_were() {
    for text in ["", "{\"format\": ", "[]", "{\"some\": \"json\"}"] {
        let computer = Computer::new();
        computer.with_vim();
        computer.write(text);
        let (window, notice) = computer.open();
        let Some(PreferencesNotice::Restored {
            damaged: Some(damaged),
        }) = notice
        else {
            panic!("{text}: {notice:?}");
        };
        assert_eq!(fs::read_to_string(damaged).unwrap(), text);
        assert!(window.is_on(Switch::Vim));
        assert_eq!(window.problem(), None);
        window.turn(Switch::LineNumbers, false);
        window.close().unwrap();
        let again = computer.window();
        assert!(again.is_on(Switch::Vim) && !again.is_on(Switch::LineNumbers));
    }
}

#[test]
fn damaged_preferences_without_a_good_version_give_defaults() {
    let computer = Computer::new();
    computer.with_vim();
    fs::remove_dir_all(computer.data().join("work")).unwrap();
    computer.write("{");
    let (window, notice) = computer.open();
    let Some(PreferencesNotice::StartedAfresh { damaged }) = notice else {
        panic!("{notice:?}");
    };
    assert_eq!(fs::read_to_string(damaged).unwrap(), "{");
    assert!(!window.is_on(Switch::Vim));
    window.turn(Switch::Vim, true);
    window.close().unwrap();
    assert!(computer.window().is_on(Switch::Vim));
}

#[test]
fn a_damaged_last_good_version_does_not_stop_the_start() {
    let computer = Computer::new();
    computer.with_vim();
    for entry in fs::read_dir(computer.data().join("work")).unwrap() {
        fs::write(entry.unwrap().path(), "{").unwrap();
    }
    computer.write("{");
    let (window, notice) = computer.open();
    assert!(
        matches!(notice, Some(PreferencesNotice::StartedAfresh { .. })),
        "{notice:?}"
    );
    assert!(!window.is_on(Switch::Vim));
}

#[test]
fn windows_that_start_together_with_damaged_preferences_repair_them_once() {
    let computer = Computer::new();
    computer.with_vim();
    computer.write("{");
    let start = Barrier::new(WINDOWS);
    let open = || {
        start.wait();
        let (window, notice) = computer.open();
        let is_on = window.is_on(Switch::Vim);
        window.close().unwrap();
        (is_on, notice)
    };
    let opened: Vec<_> = std::thread::scope(|scope| {
        let windows: Vec<_> = (0..WINDOWS).map(|_| scope.spawn(open)).collect();
        windows.into_iter().map(|it| it.join().unwrap()).collect()
    });
    assert!(opened.iter().all(|(is_on, _)| *is_on), "{opened:?}");
    let notices: Vec<_> = opened.iter().filter_map(|(_, it)| it.as_ref()).collect();
    assert!(!notices.is_empty());
    for notice in notices {
        assert!(
            matches!(notice, PreferencesNotice::Restored { .. }),
            "{notice:?}"
        );
    }
    assert_eq!(computer.damaged_files().len(), 1);
}

#[test]
fn windows_that_start_together_for_the_first_time_share_one_file() {
    let computer = Computer::new();
    let start = Barrier::new(WINDOWS);
    let open = |switch: Switch| {
        start.wait();
        let window = computer.window();
        window.turn(switch, !window.is_on(switch));
        window.close().unwrap();
    };
    std::thread::scope(|scope| {
        for switch in Switch::ALL.into_iter().take(WINDOWS) {
            scope.spawn(move || open(switch));
        }
    });
    let content: Value = serde_json::from_str(&computer.text()).unwrap();
    assert_eq!(content["settings"].as_object().unwrap().len(), WINDOWS);
}

#[test]
fn preferences_of_a_newer_version_are_never_touched() {
    let computer = Computer::new();
    computer.with_vim();
    let newer = computer.text().replace("\"version\": 1", "\"version\": 9");
    computer.write(&newer);
    let (window, notice) = computer.open();
    let problem = StoreError::NewerFormat(9);
    assert_eq!(notice, Some(PreferencesNotice::NotKept(problem.clone())));
    assert_eq!(window.problem(), Some(problem));
    assert!(window.is_on(Switch::Vim));
    window.turn(Switch::LineNumbers, false);
    window.remember_project(computer.0.path());
    assert!(!window.is_on(Switch::LineNumbers));
    assert_eq!(window.recent_projects().len(), 1);
    window.start_closing();
    assert!(window.is_ready_to_close());
    window.close().unwrap();
    assert_eq!(computer.text(), newer);
}

#[test]
fn a_folder_that_cannot_be_used_does_not_stop_the_start() {
    let folder = Folder::new();
    folder.write("file");
    let data = folder.path().join("file");
    let (window, notice) = ComputerSettings::open(&data, &data.join("work"), || {});
    assert!(
        matches!(notice, Some(PreferencesNotice::NotKept(_))),
        "{notice:?}"
    );
    assert!(!window.is_on(Switch::LineNumbers));
    window.turn(Switch::Vim, true);
    assert!(window.is_on(Switch::LineNumbers));
    assert!(window.is_on(Switch::Vim));
}

#[test]
fn unknown_and_unreadable_settings_survive_a_change() {
    let computer = Computer::new();
    computer.write(
        r#"{"format": "odist-preferences", "version": 1, "later": [1],
        "settings": {"editor/lineNumbers": "maybe", "huge": 1e999, "acme/x": {"b": 2}}}"#,
    );
    let window = computer.window();
    assert!(!window.is_on(Switch::LineNumbers));
    window.turn(Switch::Vim, true);
    assert!(window.is_on(Switch::LineNumbers));
    window.close().unwrap();
    let text = computer.text();
    for kept in [
        "\"later\": [1]",
        "\"huge\": 1e999",
        "\"acme/x\": {\"b\": 2}",
        "\"maybe\"",
    ] {
        assert!(text.contains(kept), "{text}");
    }
}

#[test]
fn the_window_is_told_when_changes_are_saved_and_closing_can_be_awaited() {
    let computer = Computer::new();
    let calls = Arc::new(AtomicUsize::new(0));
    let (told, hears) = mpsc::channel();
    let counted = calls.clone();
    let (window, _) =
        ComputerSettings::open(&computer.data(), &computer.data().join("work"), move || {
            counted.fetch_add(1, Ordering::Relaxed);
            told.send(()).ok();
        });
    window.turn(Switch::Vim, true);
    hears.recv_timeout(PATIENCE).unwrap();
    assert!(computer.text().contains("vimEnabled"));
    assert!(!window.is_ready_to_close());
    window.start_closing();
    eventually("the end", || window.is_ready_to_close());
    window.close().unwrap();
    assert!(calls.load(Ordering::Relaxed) >= 1);
}

#[test]
fn preferences_are_no_project() {
    let computer = Computer::new();
    computer.with_vim();
    let work = computer.data().join("work");
    let opened = odist_store::ProjectFile::open(&computer.file(), &work, SettingsKind::Project);
    assert_eq!(opened.err(), Some(StoreError::NotAnOdistFile));
}
