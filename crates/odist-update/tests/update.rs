#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use odist_update::{
    Installation, Release, ReleaseFile, Restarted, SigningKey, Started, UpdateError, confirm_start,
    former_of, new_beside, receive, replace, sign, start_watched, start_when_free,
};
use proptest::prelude::*;
use sha2::{Digest, Sha256};
use std::fs;
use std::ops::ControlFlow;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime};

const PROGRAM: &[u8] = b"the new program";
const CHILD: &str = "ODIST_UPDATE_CHILD";
const LONG: Duration = Duration::from_secs(60);
const SHORT: Duration = Duration::from_millis(300);

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let name = format!("odist-update-{}-{number}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn file(&self, name: &str, content: &[u8]) -> PathBuf {
        let file = self.0.join(name);
        fs::write(&file, content).unwrap();
        file
    }

    fn wait_until_removable(&self) {
        let start = std::time::Instant::now();
        while self.0.exists() && fs::remove_dir_all(&self.0).is_err() {
            assert!(start.elapsed() < LONG);
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn names(&self) -> Vec<String> {
        let entries = fs::read_dir(&self.0).unwrap();
        let mut names: Vec<String> = entries
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn key(seed: u8) -> SigningKey {
    SigningKey::from_bytes(&[seed; 32])
}

fn program_file() -> ReleaseFile {
    ReleaseFile {
        name: "odist-linux".to_owned(),
        size: PROGRAM.len() as u64,
        hash: Sha256::digest(PROGRAM).into(),
    }
}

fn release() -> Release {
    Release {
        version: "0.2.0".parse().unwrap(),
        files: [("linux-x86_64".to_owned(), program_file())].into(),
    }
}

fn read_signed(description: &str) -> Result<Release, UpdateError> {
    let signature = sign(description.as_bytes(), &key(1));
    Release::read(
        description.as_bytes(),
        &signature.to_bytes(),
        &key(1).verifying_key(),
    )
}

#[test]
fn a_signed_release_is_read_as_it_was_written() {
    assert_eq!(read_signed(&release().write()).unwrap(), release());
    let read = release();
    assert_eq!(read.file_for("linux-x86_64").unwrap(), &program_file());
    let missing = read.file_for("windows-x86_64");
    assert!(matches!(missing, Err(UpdateError::NoProgram)));
}

#[test]
fn a_release_signed_by_somebody_else_is_refused() {
    let text = release().write();
    let trusted = key(1).verifying_key();
    let foreign = sign(text.as_bytes(), &key(2)).to_bytes();
    for signature in [&foreign[..], &[0; 64], &[], b"short"] {
        let read = Release::read(text.as_bytes(), signature, &trusted);
        assert!(matches!(read, Err(UpdateError::NotSigned)));
    }
}

#[test]
fn only_newer_versions_count() {
    for (running, is_newer) in [
        ("0.1.9", true),
        ("0.2.0-beta.1", true),
        ("0.2.0", false),
        ("0.2.0+other", false),
        ("0.10.0", false),
        ("1.0.0", false),
    ] {
        let running = running.parse().unwrap();
        assert_eq!(release().is_newer_than(&running), is_newer, "{running}");
    }
}

#[test]
fn a_signed_description_that_makes_no_sense_is_refused() {
    let good = release().write();
    let hash = "0123456789abcdef".repeat(4);
    for (from, to) in [
        ("0.2.0", "two"),
        ("odist-linux", "../odist"),
        ("odist-linux", ".odist"),
        ("odist-linux", ""),
        ("\"size\":15", "\"size\":-1"),
        ("\"size\":15", "\"size\":99999999999"),
        ("\"sha256\":\"", "\"sha256\":\"0"),
    ] {
        let bad = good.replacen(from, to, 1);
        assert_ne!(bad, good, "{from}");
        assert!(
            matches!(read_signed(&bad), Err(UpdateError::Unreadable)),
            "{to}"
        );
    }
    let spaces = " ".repeat(odist_update::MAX_DESCRIPTION_BYTES);
    let long = good + &spaces;
    assert!(matches!(read_signed(&long), Err(UpdateError::Unreadable)));
    let odd = format!(
        r#"{{"version":"1.0.0","files":{{"a":{{"name":"a","size":1,"sha256":"{hash}é"}}}}}}"#
    );
    assert!(matches!(read_signed(&odd), Err(UpdateError::Unreadable)));
}

#[test]
fn a_download_is_kept_only_when_it_is_the_released_program() {
    let folder = Folder::new();
    let target = folder.0.join("download");
    let mut seen = 0;
    receive(PROGRAM, &program_file(), &target, |size| {
        seen = size;
        ControlFlow::Continue(())
    })
    .unwrap();
    assert_eq!((fs::read(&target).unwrap(), seen), (PROGRAM.to_vec(), 15));
    for wrong in [
        &b"the bad program"[..],
        b"the new",
        b"the new program and more",
        b"",
    ] {
        let received = receive(wrong, &program_file(), &target, |_| {
            ControlFlow::Continue(())
        });
        assert!(matches!(received, Err(UpdateError::Changed)));
        assert!(folder.names().is_empty());
    }
}

#[test]
fn a_program_is_replaced_and_can_come_back() {
    let folder = Folder::new();
    let program = folder.file("odist", b"old");
    for _ in 0..2 {
        let new = folder.file(".odist.new", b"new");
        assert_eq!(new, new_beside(&program));
        let replaced = replace(&program, &new).unwrap();
        assert_eq!(fs::read(replaced.program()).unwrap(), b"new");
        assert_eq!(fs::read(former_of(&program)).unwrap(), b"old");
        replaced.undo().unwrap();
        assert_eq!(fs::read(&program).unwrap(), b"old");
        assert_eq!(folder.names(), ["odist"]);
    }
    let new = folder.file(".odist.new", b"new");
    let kept = replace(&program, &new).unwrap();
    for _ in 0..2 {
        Installation::of(&program).tidy().unwrap();
        assert_eq!(folder.names(), ["odist"]);
    }
    assert!(kept.undo().is_err());
    assert_eq!(fs::read(&program).unwrap(), b"new");
}

#[test]
fn a_download_waits_a_day_for_the_restart() {
    let folder = Folder::new();
    let program = folder.file("odist", b"old");
    let new = folder.file(".odist.new", b"new");
    let installation = Installation::of(&program);
    installation.tidy().unwrap();
    assert_eq!(folder.names(), [".odist.new", "odist"]);
    let two_days_ago = SystemTime::now() - Duration::from_secs(2 * 24 * 60 * 60);
    let file = fs::File::options().write(true).open(&new).unwrap();
    file.set_modified(two_days_ago).unwrap();
    drop(file);
    installation.tidy().unwrap();
    assert_eq!(folder.names(), ["odist"]);
}

#[test]
fn a_mac_program_is_a_folder_and_is_replaced_whole() {
    let folder = Folder::new();
    let bundle = |name: &str, content: &str| {
        let bundle = folder.0.join(name);
        fs::create_dir_all(bundle.join("Contents")).unwrap();
        fs::write(bundle.join("Contents/odist"), content).unwrap();
        bundle
    };
    let program = bundle("Odist.app", "old");
    let read = || fs::read_to_string(program.join("Contents/odist")).unwrap();
    let replaced = replace(&program, &bundle(".Odist.app.new", "new")).unwrap();
    assert_eq!(read(), "new");
    replaced.undo().unwrap();
    assert_eq!(read(), "old");
    assert_eq!(folder.names(), ["Odist.app"]);
}

#[test]
fn a_failed_replacement_leaves_the_program_as_it_was() {
    let folder = Folder::new();
    let program = folder.file("odist", b"old");
    assert!(replace(&program, &folder.0.join("missing")).is_err());
    assert_eq!(fs::read(&program).unwrap(), b"old");
    assert_eq!(folder.names(), ["odist"]);
}

#[test]
fn a_running_program_can_be_replaced() {
    let folder = Folder::new();
    let program = folder
        .0
        .join(format!("running{}", std::env::consts::EXE_SUFFIX));
    fs::copy(std::env::current_exe().unwrap(), &program).unwrap();
    let mut running = start_when_free(&mut child(&program, "waits")).unwrap();
    let new = folder.file("new", b"new");
    let replaced = replace(&program, &new).unwrap();
    assert_eq!(fs::read(replaced.program()).unwrap(), b"new");
    running.kill().unwrap();
    running.wait().unwrap();
}

#[cfg(target_os = "linux")]
#[test]
fn a_program_that_is_still_held_open_for_writing_starts_once_it_is_free() {
    let folder = Folder::new();
    let program = folder.0.join("held");
    fs::copy(std::env::current_exe().unwrap(), &program).unwrap();
    let held = fs::OpenOptions::new().append(true).open(&program).unwrap();
    let busy = child(&program, "ends").spawn().unwrap_err();
    assert_eq!(busy.kind(), std::io::ErrorKind::ExecutableFileBusy);
    let release = std::thread::spawn(move || {
        std::thread::sleep(SHORT);
        drop(held);
    });
    let mut started = start_when_free(&mut child(&program, "ends")).unwrap();
    assert!(started.wait().unwrap().success());
    release.join().unwrap();
}

fn child(program: &std::path::Path, behaviour: &str) -> Command {
    let mut command = Command::new(program);
    command
        .args(["--exact", "behaves_as_a_child"])
        .stdout(std::process::Stdio::null())
        .env(CHILD, behaviour);
    command
}

#[test]
fn behaves_as_a_child() {
    let Ok(behaviour) = std::env::var(CHILD) else {
        return;
    };
    if behaviour == "starts" {
        confirm_start().unwrap();
    }
    if behaviour == "waits" {
        std::thread::sleep(LONG);
    }
}

#[test]
fn the_former_program_learns_whether_the_new_one_started() {
    let folder = Folder::new();
    let sign = folder.file("started", b"from an earlier time");
    let own = std::env::current_exe().unwrap();
    for (behaviour, patience, expected) in [
        ("ends", LONG, Started::EndedEarly),
        ("waits", SHORT, Started::SaidNothing),
    ] {
        let started = start_watched(child(&own, behaviour), &sign, patience).unwrap();
        assert_eq!(started, expected);
    }
    assert!(folder.names().is_empty());
}

#[test]
fn a_program_that_starts_says_so() {
    let folder = Folder::new();
    let own = std::env::current_exe().unwrap();
    let started = start_watched(child(&own, "starts"), &folder.0.join("started"), LONG).unwrap();
    assert_eq!(started, Started::Yes);
}

#[test]
fn a_child_that_starts() {
    confirm_start().unwrap();
}

#[test]
fn a_child_that_ends() {}

#[test]
fn a_restart_leaves_a_program_that_starts() {
    for (child, expected) in [
        ("a_child_that_starts", Restarted::New),
        ("a_child_that_ends", Restarted::Former),
    ] {
        let folder = Folder::new();
        let own = std::env::current_exe().unwrap();
        let program = folder
            .0
            .join(format!("odist{}", std::env::consts::EXE_SUFFIX));
        fs::copy(&own, &program).unwrap();
        fs::copy(&own, new_beside(&program)).unwrap();
        let installation = Installation::of(&program);
        let arguments = ["--exact".into(), child.into()];
        let restarted = installation.restart(&arguments, LONG).unwrap();
        assert_eq!(restarted, expected);
        assert!(program.is_file());
        let is_replaced = expected == Restarted::New;
        assert_eq!(former_of(&program).is_file(), is_replaced);
        folder.wait_until_removable();
    }
}

#[test]
fn a_missing_download_starts_the_same_program_again() {
    let folder = Folder::new();
    let program = folder
        .0
        .join(format!("odist{}", std::env::consts::EXE_SUFFIX));
    fs::copy(std::env::current_exe().unwrap(), &program).unwrap();
    let arguments = ["--exact".into(), "a_child_that_ends".into()];
    let restarted = Installation::of(&program).restart(&arguments, LONG);
    assert_eq!(restarted.unwrap(), Restarted::Former);
    folder.wait_until_removable();
}

#[test]
fn a_mac_program_is_known_by_its_bundle() {
    let of = |path: &str| Installation::of(path.as_ref()).program().to_owned();
    let inside = "/Applications/Odist.app/Contents/MacOS/odist";
    assert_eq!(of(inside), PathBuf::from("/Applications/Odist.app"));
    for alone in ["/home/me/odist", "/home/my.app/odist"] {
        assert_eq!(of(alone), PathBuf::from(alone));
    }
}

proptest! {
    #[test]
    fn no_change_to_a_signed_release_is_accepted(place in any::<prop::sample::Index>(), bit in 0..8_u32) {
        let mut text = release().write().into_bytes();
        let signature = sign(&text, &key(1)).to_bytes();
        let place = place.index(text.len());
        text[place] ^= 1_u8 << bit;
        let read = Release::read(&text, &signature, &key(1).verifying_key());
        prop_assert!(matches!(read, Err(UpdateError::NotSigned)));
    }

    #[test]
    fn any_signed_text_is_read_or_refused(text in ".{0,200}") {
        let _ = read_signed(&text);
    }
}
