use crate::shelf::{Shelf, TestFolder};
use gpui::TestAppContext;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const FOLDER_OF_CHILD: &str = "SCRIBE_FILES_CRASH_FOLDER";
const CHILD: &str = "crash::types_until_it_is_killed";
const PAUSE_BETWEEN_KEYS: Duration = Duration::from_millis(10);
const KEYS_BEFORE_THE_CRASH: usize = 200;
const LONGEST_LOSS: Duration = Duration::from_secs(1);
const PATIENCE: Duration = Duration::from_secs(60);

fn typed_in(folder: &Path) -> Vec<Duration> {
    let text = fs::read_to_string(folder.join("typed")).unwrap_or_default();
    let times = text.lines().filter_map(|line| line.parse().ok());
    times.map(Duration::from_micros).collect()
}

#[gpui::test]
fn types_until_it_is_killed(cx: &mut TestAppContext) {
    use std::io::Write;
    let Some(folder) = std::env::var_os(FOLDER_OF_CHILD).map(PathBuf::from) else {
        return;
    };
    let folder = TestFolder(folder);
    let mut shelf = Shelf::new(&folder, cx);
    shelf.open_book(&folder);
    let mut typed = fs::File::create(folder.0.join("typed")).unwrap();
    let start = Instant::now();
    loop {
        shelf.write("x");
        writeln!(typed, "{}", start.elapsed().as_micros()).unwrap();
        std::thread::sleep(PAUSE_BETWEEN_KEYS);
    }
}

#[gpui::test]
fn a_killed_program_loses_at_most_a_second_of_typing(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "");
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([CHILD, "--exact"])
        .env(FOLDER_OF_CHILD, &folder.0)
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let start = Instant::now();
    while typed_in(&folder.0).len() < KEYS_BEFORE_THE_CRASH {
        assert!(start.elapsed() < PATIENCE, "nothing was typed");
        assert!(child.try_wait().unwrap().is_none(), "the child ended");
        std::thread::sleep(PAUSE_BETWEEN_KEYS);
    }
    child.kill().unwrap();
    child.wait().unwrap();
    let typed = typed_in(&folder.0);
    let mut shelf = Shelf::new(&folder, cx);
    shelf.open_book(&folder);
    let kept = shelf.text().len();
    let end = *typed.last().unwrap();
    let lost = typed.get(kept).map_or(Duration::ZERO, |first| end - *first);
    println!("{kept} of {} letters were kept, {lost:?} lost", typed.len());
    assert!(lost <= LONGEST_LOSS, "{lost:?} of typing were lost");
    assert!(shelf.messages()[0].contains("not closed properly"));
    shelf.finish_and_wait();
}
