use crate::working_copy::Sent;
use crate::{DocumentStore, Publication, StoreError};
use odist_core::{Document, LogEntry};
use odist_interchange::Asset;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const ATTEMPTS_AT_END: u32 = 5;
const PAUSE_AT_END: Duration = Duration::from_millis(200);

#[derive(Clone, Copy, Debug)]
pub struct Pace {
    pub publish_when_idle: Duration,
    pub publish_at_latest: Duration,
    pub publish_again: Duration,
    pub save_again: Duration,
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            publish_when_idle: Duration::from_secs(5),
            publish_at_latest: Duration::from_secs(60),
            publish_again: Duration::from_secs(30),
            save_again: Duration::from_secs(2),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsaved {
    pub document: Document,
    pub entries: Vec<LogEntry>,
    pub assets: Vec<Asset>,
}

impl Unsaved {
    fn followed_by(mut self, next: Self) -> Self {
        self.entries.extend(next.entries);
        self.assets.extend(next.assets);
        Self {
            document: next.document,
            ..self
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[must_use = "it says whether text is only in memory"]
pub struct SaveStatus {
    pub unsaved_since: Option<Instant>,
    pub save_problem: Option<StoreError>,
    pub merge_problem: Option<StoreError>,
    pub has_unpublished_changes: bool,
    pub publish_problem: Option<StoreError>,
}

#[must_use = "it may hold text that could not be saved"]
pub struct Closed {
    pub unsaved: Option<Unsaved>,
    pub still_open: Option<DocumentStore>,
    pub outcome: Result<Publication, StoreError>,
}

pub type AssetResult = Result<Option<Asset>, StoreError>;
pub type CopyResult = Result<Vec<String>, StoreError>;
type Changed = Arc<dyn Fn() + Send + Sync>;
type Ending = (Option<DocumentStore>, Result<Publication, StoreError>);
type AssetReceiver = Box<dyn FnOnce(AssetResult) + Send>;
type CopyReceiver = Box<dyn FnOnce(CopyResult) + Send>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyAs {
    SameChapter,
    NewChapter,
}

impl CopyAs {
    pub fn document(self, document: &Document) -> Document {
        match self {
            Self::SameChapter => document.clone(),
            Self::NewChapter => document.duplicate(),
        }
    }
}

enum Request {
    ReadAsset(String, AssetReceiver),
    SaveCopy(PathBuf, CopyAs, CopyReceiver),
}

#[derive(Default)]
struct Shared {
    waiting: Option<Unsaved>,
    newest: Option<Unsaved>,
    must_publish: bool,
    has_sent: bool,
    must_end: bool,
    has_ended: bool,
    requests: VecDeque<Request>,
    status: SaveStatus,
    publications: Vec<Publication>,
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

    fn wait<'a>(
        &self,
        shared: MutexGuard<'a, Shared>,
        until: Option<Instant>,
    ) -> MutexGuard<'a, Shared> {
        let Some(until) = until else {
            let waited = self.changed.wait(shared);
            return waited.unwrap_or_else(PoisonError::into_inner);
        };
        let time = until.saturating_duration_since(Instant::now());
        let waited = self.changed.wait_timeout(shared, time);
        waited.unwrap_or_else(PoisonError::into_inner).0
    }
}

#[must_use = "dropping the writer loses text that could not be saved; call close"]
pub struct DocumentWriter {
    meeting: Arc<Meeting>,
    thread: Option<JoinHandle<Ending>>,
}

fn stopped() -> StoreError {
    StoreError::Unreachable("saving has stopped".to_owned())
}

impl DocumentWriter {
    pub fn new(
        store: DocumentStore,
        pace: Pace,
        changed: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, StoreError> {
        let meeting = Arc::new(Meeting::default());
        let has_unpublished = store.has_unpublished_changes()?;
        meeting.shared().status.has_unpublished_changes = has_unpublished;
        let now = Instant::now();
        let worker = Worker {
            meeting: meeting.clone(),
            store,
            pace,
            changed: Arc::new(changed),
            save_after: None,
            merge_at: None,
            first_unpublished: has_unpublished.then_some(now),
            publish_at: has_unpublished.then(|| now + pace.publish_again),
            attempts_at_end: 0,
            sending: None,
        };
        let thread = std::thread::Builder::new()
            .name("odist writer".to_owned())
            .spawn(move || worker.run())?;
        Ok(Self {
            meeting,
            thread: Some(thread),
        })
    }

    pub fn save(&self, document: Document, entries: Vec<LogEntry>, assets: Vec<Asset>) {
        let next = Unsaved {
            document,
            entries,
            assets,
        };
        self.meeting.tell(|shared| {
            let status = &mut shared.status;
            status.unsaved_since.get_or_insert_with(Instant::now);
            let add = |before: Option<Unsaved>, next: Unsaved| match before {
                Some(before) => before.followed_by(next),
                None => next,
            };
            shared.newest = Some(add(shared.newest.take(), next.clone()));
            shared.waiting = Some(add(shared.waiting.take(), next));
        });
    }

    pub fn unsaved(&self) -> Option<Unsaved> {
        self.meeting.shared().newest.clone()
    }

    pub fn publish_now(&self) {
        self.meeting.tell(|shared| shared.must_publish = true);
    }

    pub fn status(&self) -> SaveStatus {
        let mut status = self.meeting.shared().status.clone();
        let has_stopped = self.thread.as_ref().is_none_or(JoinHandle::is_finished);
        if has_stopped {
            status.save_problem.get_or_insert_with(stopped);
        }
        status
    }

    pub fn take_publications(&self) -> Vec<Publication> {
        std::mem::take(&mut self.meeting.shared().publications)
    }

    pub fn request_asset(&self, id: &str, receive: impl FnOnce(AssetResult) + Send + 'static) {
        self.request(Request::ReadAsset(id.to_owned(), Box::new(receive)));
    }

    pub fn request_copy(
        &self,
        path: PathBuf,
        copy_as: CopyAs,
        receive: impl FnOnce(CopyResult) + Send + 'static,
    ) {
        self.request(Request::SaveCopy(path, copy_as, Box::new(receive)));
    }

    fn request(&self, request: Request) {
        let mut request = Some(request);
        self.meeting.tell(|shared| {
            if !shared.has_ended {
                shared.requests.extend(request.take());
            }
        });
        if let Some(request) = request {
            request.refuse();
        }
    }

    pub fn wait_until_saved(&self, longest: Duration) -> bool {
        let end = Instant::now() + longest;
        let mut shared = self.meeting.shared();
        while shared.newest.is_some() && !shared.has_ended && Instant::now() < end {
            shared = self.meeting.wait(shared, Some(end));
        }
        shared.newest.is_none()
    }

    pub fn start_closing(&self) {
        self.meeting.tell(|shared| shared.must_end = true);
    }

    pub fn is_ready_to_close(&self) -> bool {
        self.meeting.shared().has_ended
    }

    pub fn close(mut self) -> Closed {
        self.end()
    }

    fn end(&mut self) -> Closed {
        self.start_closing();
        let thread = self.thread.take().map(JoinHandle::join);
        let (still_open, outcome) = match thread {
            Some(Ok(ending)) => ending,
            Some(Err(_)) | None => (None, Err(stopped())),
        };
        Closed {
            unsaved: self.meeting.shared().newest.take(),
            still_open,
            outcome,
        }
    }
}

impl Drop for DocumentWriter {
    fn drop(&mut self) {
        if self.thread.is_none() {
            return;
        }
        let closed = self.end();
        if closed.unsaved.is_some() {
            let problem = closed.outcome.err().map(|error| error.to_string());
            tracing::error!(problem, "a writer was dropped with text that is not saved");
        }
    }
}

impl Request {
    fn refuse(self) {
        match self {
            Self::ReadAsset(_, receive) => receive(Err(stopped())),
            Self::SaveCopy(_, _, receive) => receive(Err(stopped())),
        }
    }
}

struct Worker {
    meeting: Arc<Meeting>,
    store: DocumentStore,
    pace: Pace,
    changed: Changed,
    save_after: Option<Instant>,
    merge_at: Option<Instant>,
    first_unpublished: Option<Instant>,
    publish_at: Option<Instant>,
    attempts_at_end: u32,
    sending: Option<JoinHandle<Sent>>,
}

struct SentMark(Arc<Meeting>);

impl Drop for SentMark {
    fn drop(&mut self) {
        self.0.tell(|shared| shared.has_sent = true);
    }
}

struct EndMark(Arc<Meeting>, Changed);

impl Drop for EndMark {
    fn drop(&mut self) {
        let mut left = VecDeque::new();
        self.0.tell(|shared| {
            shared.has_ended = true;
            left = std::mem::take(&mut shared.requests);
        });
        left.into_iter().for_each(Request::refuse);
        (self.1)();
    }
}

enum Task {
    Save(Unsaved),
    Merge,
    Publish,
    FinishPublishing,
    Answer(Request),
    End,
}

impl Worker {
    fn run(mut self) -> Ending {
        let _end = EndMark(self.meeting.clone(), self.changed.clone());
        loop {
            match self.next_task() {
                Task::Save(unsaved) => self.save(unsaved),
                Task::Merge => self.merge(),
                Task::Publish => self.publish(),
                Task::FinishPublishing => self.finish_publishing(),
                Task::Answer(request) => self.answer(request),
                Task::End if self.meeting.shared().waiting.is_some() => {
                    let problem = self.meeting.shared().status.save_problem.clone();
                    return (Some(self.store), Err(problem.unwrap_or_else(stopped)));
                }
                Task::End => return (None, self.store.close()),
            }
        }
    }

    fn next_task(&mut self) -> Task {
        let meeting = self.meeting.clone();
        let mut shared = meeting.shared();
        loop {
            let now = Instant::now();
            let is_due = |time: Option<Instant>| time.is_some_and(|time| time <= now);
            if shared.must_end && self.attempts_at_end == 0 {
                self.save_after = None;
            }
            if shared.has_sent {
                return Task::FinishPublishing;
            }
            let may_publish = self.sending.is_none() && !shared.must_end;
            if may_publish && is_due(self.publish_at) {
                return Task::Publish;
            }
            let may_save = self.save_after.is_none() || is_due(self.save_after);
            let has_given_up = self.attempts_at_end >= ATTEMPTS_AT_END;
            if may_save
                && !has_given_up
                && let Some(unsaved) = shared.waiting.take()
            {
                self.attempts_at_end += u32::from(shared.must_end);
                return Task::Save(unsaved);
            }
            if let Some(request) = shared.requests.pop_front() {
                return Task::Answer(request);
            }
            let is_done = shared.waiting.is_none() || has_given_up;
            if shared.must_end && is_done && self.sending.is_none() {
                return Task::End;
            }
            if is_due(self.merge_at) {
                return Task::Merge;
            }
            if may_publish && std::mem::take(&mut shared.must_publish) {
                return Task::Publish;
            }
            let save_after = self.save_after.filter(|_| shared.waiting.is_some());
            let publish_at = self.publish_at.filter(|_| may_publish);
            let times = [save_after, self.merge_at, publish_at];
            shared = meeting.wait(shared, times.into_iter().flatten().min());
        }
    }

    fn save(&mut self, unsaved: Unsaved) {
        let start = Instant::now();
        let saved = self
            .store
            .save(&unsaved.document, &unsaved.entries, &unsaved.assets);
        let has_unpublished = self.store.has_unpublished_changes().unwrap_or(false);
        let now = Instant::now();
        let pause = match self.attempts_at_end {
            0 => self.pace.save_again,
            _ => PAUSE_AT_END,
        };
        self.save_after = saved.is_err().then(|| now + pause);
        if saved.is_ok() {
            self.plan_merge();
        }
        if saved.is_ok() && has_unpublished {
            let first = *self.first_unpublished.get_or_insert(now);
            let latest = first + self.pace.publish_at_latest;
            self.publish_at = Some(latest.min(now + self.pace.publish_when_idle));
        }
        let merge_problem = self.store.merge_problem().cloned();
        self.meeting.tell(|shared| {
            match &saved {
                Ok(()) => {
                    shared.newest = shared.waiting.clone();
                    let is_saved = shared.waiting.is_none();
                    shared.status.unsaved_since = (!is_saved).then_some(start);
                }
                Err(_) => {
                    let waiting = shared.waiting.take();
                    shared.waiting = Some(match waiting {
                        Some(next) => unsaved.followed_by(next),
                        None => unsaved,
                    });
                }
            }
            shared.status.has_unpublished_changes = has_unpublished;
            shared.status.save_problem = saved.err();
            shared.status.merge_problem = merge_problem;
        });
        (self.changed)();
    }

    fn plan_merge(&mut self) {
        let is_open = self.store.merge_problem().is_some();
        self.merge_at = is_open.then(|| Instant::now() + self.pace.save_again);
    }

    fn merge(&mut self) {
        self.store.merge_again().ok();
        self.plan_merge();
        let problem = self.store.merge_problem().cloned();
        self.meeting
            .tell(|shared| shared.status.merge_problem = problem);
        (self.changed)();
    }

    fn publish(&mut self) {
        self.first_unpublished = None;
        self.publish_at = None;
        match self.store.start_publishing() {
            Ok(None) => self.report_published(Ok(Publication::default())),
            Err(error) => self.report_published(Err(error)),
            Ok(Some(outgoing)) => {
                let end = SentMark(self.meeting.clone());
                let send = move || {
                    let _end = end;
                    outgoing.send()
                };
                let thread = std::thread::Builder::new().name("odist sender".to_owned());
                match thread.spawn(send) {
                    Ok(sending) => self.sending = Some(sending),
                    Err(error) => {
                        self.meeting.shared().has_sent = false;
                        self.report_published(Err(error.into()));
                    }
                }
            }
        }
    }

    fn finish_publishing(&mut self) {
        self.meeting.shared().has_sent = false;
        let sent = self.sending.take().map(JoinHandle::join);
        let published = match sent {
            Some(Ok(sent)) => self.store.finish_publishing(sent),
            Some(Err(_)) | None => Err(stopped()),
        };
        self.report_published(published);
    }

    fn report_published(&mut self, published: Result<Publication, StoreError>) {
        if published.is_err() {
            self.publish_at = Some(Instant::now() + self.pace.publish_again);
        }
        self.plan_merge();
        let merge_problem = self.store.merge_problem().cloned();
        let has_unpublished = self.store.has_unpublished_changes();
        self.meeting.tell(|shared| {
            shared.status.merge_problem = merge_problem;
            shared.status.has_unpublished_changes = has_unpublished.unwrap_or(published.is_err());
            match published {
                Ok(news) => {
                    shared.status.publish_problem = None;
                    if news.is_written {
                        shared.publications.push(news);
                    }
                }
                Err(error) => shared.status.publish_problem = Some(error),
            }
        });
        (self.changed)();
    }

    fn answer(&self, request: Request) {
        match request {
            Request::ReadAsset(id, receive) => receive(self.store.asset(&id)),
            Request::SaveCopy(path, copy_as, receive) => {
                let newest = self.meeting.shared().newest.clone();
                let copied = match newest {
                    Some(unsaved) => {
                        let document = copy_as.document(&unsaved.document);
                        self.store.save_copy(&path, &document, &unsaved.assets)
                    }
                    None => {
                        let document = copy_as.document(self.store.document());
                        self.store.save_copy(&path, &document, &[])
                    }
                };
                receive(copied);
            }
        }
    }
}
