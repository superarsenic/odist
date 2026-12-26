use gpui::{
    AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, Subscription, Task,
    TestAppContext, VisualTestContext, Window, div, px, size,
};
use gpui_component::Root;
use sanat_app::files::{
    Changed, Computer, Problem, Project, ProjectEvent, SaveState, Saver, name_of,
    save_with_a_writer,
};
use sanat_app::platform::{
    BarChange, Chosen, ChosenFiles, FileDialogs, Folders, TitleBarKind, TitleBars, Trash,
    use_dialogs, use_title_bars, use_trash,
};
use sanat_app::start::prepare;
use sanat_app::window::MainWindow;
use sanat_core::{Document, DocumentParts, Id, Node, Text};
use sanat_store::{
    AssetResult, Closed, CopyResult, DocumentStore, Pace, Publication, SaveStatus, StoreError,
    Unsaved, entries_of,
};
use sanat_text::{FontSources, Fonts};
use sanat_workspace::ProjectPath;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(30);

struct TestFolders {
    root: PathBuf,
    is_shared: bool,
}

impl Folders for TestFolders {
    fn data(&self) -> PathBuf {
        self.root.join("data")
    }

    fn documents(&self) -> PathBuf {
        self.root.clone()
    }

    fn former_copies(&self) -> PathBuf {
        self.root.join("former copies")
    }

    fn is_shared(&self, _: &Path) -> bool {
        self.is_shared
    }
}

type LatePicture = Box<dyn FnOnce() + Send>;

#[derive(Clone, Default)]
struct Fault {
    error: Arc<Mutex<Option<StoreError>>>,
    late_pictures: Arc<Mutex<Option<Vec<LatePicture>>>>,
}

struct FaultySaver {
    inner: Box<dyn Saver>,
    path: PathBuf,
    fault: Fault,
    kept: Mutex<Option<Unsaved>>,
    since: Instant,
}

impl FaultySaver {
    fn fault(&self) -> Option<StoreError> {
        self.fault.error.lock().unwrap().clone()
    }

    fn keep(&self, next: Unsaved) {
        let mut kept = self.kept.lock().unwrap();
        let mut entries = kept.take().map_or_else(Vec::new, |kept| kept.entries);
        entries.extend(next.entries);
        *kept = Some(Unsaved { entries, ..next });
    }
}

impl Saver for FaultySaver {
    fn save(&self, unsaved: Unsaved) {
        self.keep(unsaved);
        if self.fault().is_none() {
            self.inner.save(self.kept.lock().unwrap().take().unwrap());
        }
    }

    fn save_now(&self) {
        self.inner.save_now();
    }

    fn status(&self) -> SaveStatus {
        if self.kept.lock().unwrap().is_some() {
            return SaveStatus {
                unsaved_since: Some(self.since),
                save_problem: self.fault(),
                ..SaveStatus::default()
            };
        }
        self.inner.status()
    }

    fn take_publications(&self) -> Vec<Publication> {
        self.inner.take_publications()
    }

    fn request_asset(&self, id: &str, receive: Box<dyn FnOnce(AssetResult) + Send>) {
        let late = self.fault.late_pictures.clone();
        let receive = Box::new(move |found| match &mut *late.lock().unwrap() {
            Some(late) => late.push(Box::new(move || receive(found))),
            None => receive(found),
        });
        self.inner.request_asset(id, receive);
    }

    fn request_copy(&self, path: PathBuf, receive: Box<dyn FnOnce(CopyResult) + Send>) {
        match &*self.kept.lock().unwrap() {
            Some(kept) => {
                let copy = DocumentStore::create(&path, &kept.document, &[]);
                receive(copy.and_then(DocumentStore::close).map(|_| Vec::new()));
            }
            None => self.inner.request_copy(path, receive),
        }
    }

    fn start_closing(&self) {
        self.inner.start_closing();
    }

    fn is_ready_to_close(&self) -> bool {
        self.inner.is_ready_to_close()
    }

    fn close(self: Box<Self>) -> Closed {
        let fault = self.fault();
        let closed = self.inner.close();
        match self.kept.into_inner().unwrap() {
            Some(kept) => Closed {
                unsaved: Some(kept),
                still_open: Some(DocumentStore::open(&self.path).unwrap()),
                outcome: Err(fault.unwrap()),
            },
            None => closed,
        }
    }
}

#[derive(Clone, Default)]
struct PlannedDialogs(Rc<RefCell<VecDeque<PathBuf>>>);

impl PlannedDialogs {
    fn answer(&self) -> Task<Chosen> {
        Task::ready(Ok(self.0.borrow_mut().pop_front()))
    }
}

impl FileDialogs for PlannedDialogs {
    fn choose_files(&self, _: &str, _: &mut gpui::App) -> Task<ChosenFiles> {
        Task::ready(Ok(self.0.borrow_mut().drain(..).collect()))
    }

    fn choose_folder(&self, _: &str, _: &mut gpui::App) -> Task<Chosen> {
        self.answer()
    }

    fn choose_new_path(&self, _: &Path, _: &str, _: &mut gpui::App) -> Task<Chosen> {
        self.answer()
    }
}

#[derive(Clone, Default)]
pub struct TestTrash {
    pub thrown_away: Arc<Mutex<Vec<(String, String)>>>,
    pub is_full: Arc<AtomicBool>,
}

impl Trash for TestTrash {
    fn throw_away(&self, file: &Path) -> Result<(), String> {
        if self.is_full.load(Ordering::Relaxed) {
            return Err("The trash is full.".into());
        }
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        self.thrown_away.lock().unwrap().push((name, text_in(file)));
        std::fs::remove_file(file).map_err(|error| error.to_string())
    }
}

#[derive(Clone)]
pub struct TestTitleBars {
    pub shown: Rc<Cell<TitleBarKind>>,
    pub change: Rc<Cell<BarChange>>,
}

impl Default for TestTitleBars {
    fn default() -> Self {
        Self {
            shown: Rc::new(Cell::new(TitleBarKind::Own)),
            change: Rc::new(Cell::new(BarChange::Now)),
        }
    }
}

impl TitleBars for TestTitleBars {
    fn shown(&self, _: TitleBarKind, _: &Window) -> TitleBarKind {
        self.shown.get()
    }

    fn change(&self, wanted: TitleBarKind, _: &Window) -> BarChange {
        if self.change.get() == BarChange::Now {
            self.shown.set(wanted);
        }
        self.change.get()
    }
}

struct Room {
    project: Entity<Project>,
    _changes: Subscription,
}

impl Render for Room {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.project.read(cx).current();
        div()
            .size_full()
            .children(current.map(|chapter| chapter.read(cx).view().clone()))
    }
}

pub struct TestFolder(pub PathBuf);

impl TestFolder {
    pub fn new() -> Self {
        let folder = std::env::temp_dir().join(format!("sanat-files-{}", Id::generate()));
        std::fs::create_dir_all(folder.join("book")).unwrap();
        Self(folder)
    }

    pub fn book(&self) -> PathBuf {
        self.0.join("book")
    }

    pub fn chapter(&self, name: &str) -> PathBuf {
        self.book().join(format!("{name}.sana"))
    }

    pub fn write(&self, name: &str, text: &str) {
        let nodes = vec![Node::paragraph(Text::plain(text))];
        let parts = DocumentParts::in_order(Id::generate(), nodes);
        let document = Document::from_parts(parts).unwrap();
        let store = DocumentStore::create(&self.chapter(name), &document, &[]).unwrap();
        store.close().unwrap();
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

pub fn text_in(path: &Path) -> String {
    let store = DocumentStore::open(path).unwrap();
    let text = store.document().plain_text();
    store.close().unwrap();
    text.trim_end().to_owned()
}

pub struct Shelf {
    pub project: Entity<Project>,
    events: Rc<RefCell<Vec<ProjectEvent>>>,
    fault: Fault,
    answers: PlannedDialogs,
    pub trash: TestTrash,
    pub title_bars: TestTitleBars,
    _events: Subscription,
    pub cx: VisualTestContext,
}

impl Shelf {
    pub fn new(folder: &TestFolder, cx: &mut TestAppContext) -> Self {
        Self::in_folders(folder, false, cx)
    }

    pub fn in_folders(folder: &TestFolder, is_shared: bool, cx: &mut TestAppContext) -> Self {
        Self::shown_in(folder, is_shared, cx, |project, _, cx| Room {
            _changes: cx.observe(&project, |_, _, cx| cx.notify()),
            project,
        })
    }

    pub fn in_main_window(folder: &TestFolder, cx: &mut TestAppContext) -> Self {
        Self::shown_in(folder, false, cx, |project, window, cx| {
            let main = cx.new(|cx| MainWindow::new(project, TitleBarKind::Own, window, cx));
            Root::new(main, window, cx)
        })
    }

    fn shown_in<V: Render>(
        folder: &TestFolder,
        is_shared: bool,
        cx: &mut TestAppContext,
        show: impl FnOnce(Entity<Project>, &mut Window, &mut Context<V>) -> V,
    ) -> Self {
        cx.executor().allow_parking();
        cx.update(prepare).unwrap();
        let answers = PlannedDialogs::default();
        cx.update(|cx| use_dialogs(answers.clone(), cx));
        let trash = TestTrash::default();
        cx.update(|cx| use_trash(trash.clone(), cx));
        let title_bars = TestTitleBars::default();
        cx.update(|cx| use_title_bars(title_bars.clone(), cx));
        let fault = Fault::default();
        let computer = Arc::new(faulty_computer(folder, is_shared, fault.clone()));
        let made = Rc::new(RefCell::new(None));
        let kept = made.clone();
        let window = cx.open_window(size(px(800.0), px(600.0)), |window, cx| {
            let fonts = Fonts::new(FontSources::Bundled);
            let project = cx.new(|cx| Project::new(computer, fonts, window, cx));
            *kept.borrow_mut() = Some(project.clone());
            show(project, window, cx)
        });
        let project = made.take().unwrap();
        let events = Rc::new(RefCell::new(Vec::new()));
        let heard = events.clone();
        let subscription = cx.update(|cx| {
            cx.subscribe(&project, move |_, event: &ProjectEvent, _| {
                heard.borrow_mut().push(event.clone());
            })
        });
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.update(|window, _| window.activate_window());
        Self {
            project,
            events,
            fault,
            answers,
            trash,
            title_bars,
            _events: subscription,
            cx,
        }
    }

    pub fn act(&mut self, act: impl FnOnce(&mut Project, &mut Window, &mut Context<Project>)) {
        self.cx.update(|window, cx| {
            self.project
                .update(cx, |project, cx| act(project, window, cx));
        });
    }

    pub fn wait_for(&mut self, what: &str, mut is_reached: impl FnMut(&mut Self) -> bool) {
        let start = Instant::now();
        loop {
            self.cx.run_until_parked();
            if is_reached(self) {
                return;
            }
            assert!(
                start.elapsed() < PATIENCE,
                "it never happened: {what}; heard: {:?}",
                self.events.borrow()
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    pub fn finish_task<T: 'static>(&mut self, task: Task<T>) -> T {
        let answer = Rc::new(RefCell::new(None));
        let given = answer.clone();
        let waiting = self
            .cx
            .update(|_, cx| cx.spawn(async move |_| *given.borrow_mut() = Some(task.await)));
        self.wait_for("the task ends", |_| answer.borrow().is_some());
        drop(waiting);
        answer.take().unwrap()
    }

    pub fn wait_for_title(&mut self, title: Option<&str>) {
        self.wait_for(&format!("the title {title:?}"), |shelf| {
            shelf.title().as_deref() == title
        });
    }

    pub fn start_opening(&mut self, folder: PathBuf) {
        self.act(|project, window, cx| project.open_folder(folder, window, cx));
    }

    pub fn open_book(&mut self, folder: &TestFolder) {
        self.start_opening(folder.book());
        self.wait_for("a chapter opens", |shelf| shelf.title().is_some());
    }

    pub fn open(&mut self, name: &str) {
        let place = ProjectPath::new(&format!("{name}.sana")).unwrap();
        self.act(|project, window, cx| project.open_chapter(&place, window, cx));
        self.wait_for_title(Some(name));
    }

    pub fn close(&mut self) {
        self.act(Project::close_current);
    }

    pub fn finish(&mut self) {
        self.act(Project::finish);
    }

    pub fn is_finished(&self) -> bool {
        self.events.borrow().contains(&ProjectEvent::Finished)
    }

    pub fn finish_and_wait(&mut self) {
        self.finish();
        self.wait_for("everything is closed", |shelf| shelf.is_finished());
    }

    pub fn has_heard(&self, event: &ProjectEvent) -> bool {
        self.events.borrow().contains(event)
    }

    pub fn open_sample_of_the_earlier_version(&mut self, folder: &TestFolder) -> Problem {
        let from =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../sanat-store/tests/former/project");
        copy_folder(&from, &folder.0.join("Büch"));
        self.start_opening(folder.0.join("Büch"));
        self.wait_for_problem()
    }

    pub fn is_in(&mut self, folder: &Path) -> bool {
        self.cx
            .read(|cx| self.project.read(cx).folder() == Some(folder))
    }

    pub fn title(&mut self) -> Option<String> {
        self.cx.read(|cx| {
            let chapter = self.project.read(cx).current()?;
            Some(name_of(chapter.read(cx).path()))
        })
    }

    pub fn state(&mut self) -> SaveState {
        self.cx.read(|cx| {
            let chapter = self.project.read(cx).current().unwrap();
            chapter.read(cx).state()
        })
    }

    pub fn write(&mut self, text: &str) {
        self.cx.run_until_parked();
        self.write_at_once(text);
        self.cx.run_until_parked();
    }

    pub fn write_at_once(&mut self, text: &str) {
        self.cx.update(|window, cx| {
            let chapter = self.project.read(cx).current().unwrap().clone();
            let view = chapter.read(cx).view().clone();
            view.update(cx, |view, cx| {
                view.with_page(window, cx, |page| page.write(None, text).unwrap());
            });
        });
    }

    pub fn text(&mut self) -> String {
        self.cx.read(|cx| {
            let chapter = self.project.read(cx).current().unwrap();
            let view = chapter.read(cx).view().read(cx);
            view.page().document().plain_text().trim_end().to_owned()
        })
    }

    pub fn wait_until_saved(&mut self) {
        self.wait_for("the text is saved", |shelf| {
            shelf.cx.read(|cx| {
                let chapter = shelf.project.read(cx).current().unwrap();
                chapter.read(cx).is_saved()
            })
        });
    }

    pub fn break_disk(&mut self, error: StoreError) {
        *self.fault.error.lock().unwrap() = Some(error);
    }

    pub fn repair_disk(&mut self) {
        *self.fault.error.lock().unwrap() = None;
    }

    pub fn hold_pictures_back(&mut self) {
        *self.fault.late_pictures.lock().unwrap() = Some(Vec::new());
    }

    pub fn let_pictures_arrive(&mut self) {
        let late = self.fault.late_pictures.lock().unwrap().take();
        for arrive in late.unwrap() {
            arrive();
        }
    }

    pub fn will_choose(&mut self, path: PathBuf) {
        self.answers.0.borrow_mut().push_back(path);
    }

    pub fn messages(&self) -> Vec<String> {
        let events = self.events.borrow();
        let texts = events.iter().filter_map(|event| match event {
            ProjectEvent::Message(text) => Some(text.to_string()),
            _ => None,
        });
        texts.collect()
    }

    fn take_problem(&self) -> Option<Problem> {
        let mut events = self.events.borrow_mut();
        let is_problem = |event: &ProjectEvent| matches!(event, ProjectEvent::Problem(_));
        let place = events.iter().position(is_problem)?;
        match events.remove(place) {
            ProjectEvent::Problem(problem) => Some(problem),
            _ => None,
        }
    }

    pub fn wait_for_problem(&mut self) -> Problem {
        let mut found = None;
        self.wait_for("a problem is told", |shelf| {
            found = shelf.take_problem();
            found.is_some()
        });
        found.unwrap()
    }

    pub fn has_problem(&self) -> bool {
        self.take_problem().is_some()
    }

    pub fn choose(&mut self, problem: &Problem, label: &str) {
        let choice = problem.choices.iter().find(|choice| choice.label == label);
        let remedy = choice.unwrap().remedy.clone();
        self.act(|project, window, cx| project.apply(remedy, window, cx));
    }
}

fn faulty_computer(folder: &TestFolder, is_shared: bool, fault: Fault) -> Computer {
    let folders = TestFolders {
        root: folder.0.clone(),
        is_shared,
    };
    let start = save_with_a_writer(Pace::default());
    let book = folder.book();
    let start_saving = move |store: DocumentStore, changed: Changed| {
        let path = path_with(&book, store.document().id());
        Ok(Box::new(FaultySaver {
            inner: start(store, changed)?,
            path,
            fault: fault.clone(),
            kept: Mutex::default(),
            since: Instant::now(),
        }) as Box<dyn Saver>)
    };
    Computer::with_saver(folders, Box::new(start_saving))
}

fn path_with(book: &Path, id: Id) -> PathBuf {
    let files = entries_of(book).unwrap_or_default();
    let mut paths = files.into_iter().map(|entry| entry.path);
    let holds = |path: &PathBuf| match DocumentStore::open(path) {
        Ok(store) => store.document().id() == id,
        Err(error) => error == StoreError::InUse,
    };
    paths.find(holds).unwrap_or_default()
}

pub fn copy_folder(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_folder(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}
