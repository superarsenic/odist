use crate::StoreError;
use crate::project_file::ProjectFile;
use crate::project_text::{SettingChanges, Settings};
use serde_json::Value;
use std::collections::BTreeSet;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const ATTEMPTS_AT_END: u32 = 3;
const PAUSE_AT_END: Duration = Duration::from_millis(200);

#[derive(Clone, Copy, Debug)]
pub struct ProjectPace {
    pub save_when_idle: Duration,
    pub save_again: Duration,
}

impl Default for ProjectPace {
    fn default() -> Self {
        Self {
            save_when_idle: Duration::from_millis(300),
            save_again: Duration::from_secs(5),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[must_use = "it says whether settings are not saved"]
pub struct ProjectStatus {
    pub unsaved_since: Option<Instant>,
    pub problem: Option<StoreError>,
    pub unreadable_settings: Vec<String>,
}

#[derive(Default)]
struct Shared {
    settings: Settings,
    unsaved: SettingChanges,
    status: ProjectStatus,
    changed_elsewhere: BTreeSet<String>,
    save_at: Option<Instant>,
    must_read: bool,
    must_end: bool,
    has_ended: bool,
}

#[derive(Default)]
struct Meeting {
    shared: Mutex<Shared>,
    changed: Condvar,
}

impl Meeting {
    fn shared(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn tell(&self, change: impl FnOnce(&mut Shared)) {
        change(&mut self.shared());
        self.changed.notify_all();
    }
}

type Changed = Arc<dyn Fn() + Send + Sync>;

#[must_use = "dropping it hides settings that could not be saved; call close"]
pub struct ProjectStore {
    meeting: Arc<Meeting>,
    pace: ProjectPace,
    thread: Option<JoinHandle<()>>,
}

fn stopped() -> StoreError {
    StoreError::Unreachable("saving the project has stopped".to_owned())
}

impl ProjectStore {
    pub fn new(
        file: ProjectFile,
        pace: ProjectPace,
        changed: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, StoreError> {
        let meeting = Arc::new(Meeting::default());
        meeting.tell(|shared| {
            shared.settings = file.settings();
            shared.status.unreadable_settings = file.unreadable_settings();
        });
        let worker = Worker {
            meeting: meeting.clone(),
            file,
            pace,
            changed: Arc::new(changed),
        };
        let thread = std::thread::Builder::new()
            .name("scribe project".to_owned())
            .spawn(move || worker.run())?;
        Ok(Self {
            meeting,
            pace,
            thread: Some(thread),
        })
    }

    pub fn setting(&self, key: &str) -> Option<Value> {
        self.meeting.shared().settings.get(key).cloned()
    }

    pub fn settings(&self) -> Settings {
        self.meeting.shared().settings.clone()
    }

    pub fn set(&self, key: &str, value: Value) {
        self.change(key, Some(value));
    }

    pub fn remove(&self, key: &str) {
        self.change(key, None);
    }

    fn change(&self, key: &str, change: Option<Value>) {
        let save_at = Instant::now() + self.pace.save_when_idle;
        self.meeting.tell(|shared| {
            if shared.settings.get(key) == change.as_ref() {
                return;
            }
            match &change {
                Some(value) => shared.settings.insert(key.to_owned(), value.clone()),
                None => shared.settings.remove(key),
            };
            shared.unsaved.insert(key.to_owned(), change);
            shared.status.unsaved_since.get_or_insert_with(Instant::now);
            if shared.status.problem.is_none() {
                shared.save_at = Some(save_at);
            }
        });
    }

    pub fn read_again(&self) {
        self.meeting.tell(|shared| shared.must_read = true);
    }

    pub fn status(&self) -> ProjectStatus {
        let mut status = self.meeting.shared().status.clone();
        if self.thread.as_ref().is_none_or(JoinHandle::is_finished) {
            status.problem.get_or_insert_with(stopped);
        }
        status
    }

    pub fn take_changed_elsewhere(&self) -> BTreeSet<String> {
        std::mem::take(&mut self.meeting.shared().changed_elsewhere)
    }

    pub fn start_closing(&self) {
        self.meeting.tell(|shared| shared.must_end = true);
    }

    pub fn is_ready_to_close(&self) -> bool {
        self.meeting.shared().has_ended
    }

    pub fn close(mut self) -> Result<(), StoreError> {
        self.end()
    }

    fn end(&mut self) -> Result<(), StoreError> {
        self.start_closing();
        if let Some(thread) = self.thread.take() {
            thread.join().map_err(|_| stopped())?;
        }
        let shared = self.meeting.shared();
        match &shared.status.problem {
            Some(problem) if !shared.unsaved.is_empty() => Err(problem.clone()),
            _ => Ok(()),
        }
    }
}

impl Drop for ProjectStore {
    fn drop(&mut self) {
        if self.thread.is_none() {
            return;
        }
        if let Err(problem) = self.end() {
            tracing::error!(%problem, "a project was dropped with settings that are not saved");
        }
    }
}

struct EndMark(Arc<Meeting>, Changed);

impl Drop for EndMark {
    fn drop(&mut self) {
        self.0.tell(|shared| shared.has_ended = true);
        (self.1)();
    }
}

struct Worker {
    meeting: Arc<Meeting>,
    file: ProjectFile,
    pace: ProjectPace,
    changed: Changed,
}

impl Worker {
    fn run(mut self) {
        let _end = EndMark(self.meeting.clone(), self.changed.clone());
        while let Some(changes) = self.next_changes() {
            self.exchange(&changes);
            if self.has_waited_long_enough(&changes) {
                return;
            }
        }
        for _ in 0..ATTEMPTS_AT_END {
            let left = self.meeting.shared().unsaved.clone();
            if left.is_empty() || self.exchange(&left) || self.has_waited_long_enough(&left) {
                return;
            }
            std::thread::sleep(PAUSE_AT_END);
        }
    }

    fn has_waited_long_enough(&self, sent: &SettingChanges) -> bool {
        let shared = self.meeting.shared();
        let is_locked = shared.status.problem == Some(StoreError::InUse);
        shared.must_end && is_locked && shared.unsaved == *sent
    }

    fn next_changes(&self) -> Option<SettingChanges> {
        let mut shared = self.meeting.shared();
        loop {
            let now = Instant::now();
            if shared.must_end {
                return None;
            }
            let is_due = shared.save_at.is_some_and(|time| time <= now);
            if is_due || shared.must_read {
                shared.must_read = false;
                shared.save_at = None;
                return Some(shared.unsaved.clone());
            }
            shared = match shared.save_at {
                None => {
                    let waited = self.meeting.changed.wait(shared);
                    waited.unwrap_or_else(PoisonError::into_inner)
                }
                Some(time) => {
                    let pause = time.saturating_duration_since(now);
                    let waited = self.meeting.changed.wait_timeout(shared, pause);
                    waited.unwrap_or_else(PoisonError::into_inner).0
                }
            };
        }
    }

    fn exchange(&mut self, sent: &SettingChanges) -> bool {
        let start = Instant::now();
        let exchanged = self.file.exchange(sent);
        let is_done = exchanged.is_ok();
        self.meeting.tell(|shared| match exchanged {
            Ok(settings) => {
                shared
                    .unsaved
                    .retain(|key, change| sent.get(key) != Some(&*change));
                shared.take_over(settings);
                shared.status = ProjectStatus {
                    problem: None,
                    unsaved_since: (!shared.unsaved.is_empty()).then_some(start),
                    unreadable_settings: self.file.unreadable_settings(),
                };
            }
            Err(problem) => {
                shared.status.problem = Some(problem);
                shared.save_at = Some(Instant::now() + self.pace.save_again);
            }
        });
        (self.changed)();
        is_done
    }
}

impl Shared {
    fn take_over(&mut self, mut settings: Settings) {
        for (key, change) in &self.unsaved {
            match change {
                Some(value) => settings.insert(key.clone(), value.clone()),
                None => settings.remove(key),
            };
        }
        let keys = settings.keys().chain(self.settings.keys());
        let differing = keys.filter(|key| settings.get(*key) != self.settings.get(*key));
        self.changed_elsewhere.extend(differing.cloned());
        self.settings = settings;
    }
}
