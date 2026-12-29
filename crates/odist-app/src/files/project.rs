use super::chapter::{Chapter, ChapterEvent, ChapterLook, Ended, SaveState};
use super::chapter_types::{OtherTypes, other_types};
use super::computer::{Computer, Opened, OpeningNotes, blank_document, document_of, free_chapter};
use super::export::Exporting;
use super::headings::ClosedHeadings;
use super::mailbox::{Sender, mailbox};
use super::open_projects::{OpenProjects, is_same_folder};
use super::outlines::AwaitedPlace;
use super::problem::{
    Problem, Remedy, in_plain_words, name_of, opening_problem, opening_text, publication_text,
    quoted, title,
};
use super::project_settings::{self, ProjectLook, SettingsPlace};
use super::project_words::ProjectWords;
use super::settings::{Changed, SettingsUser};
use crate::platform::{Trash, dialogs, system_language, trash};
use gpui::{
    App, AppContext, AsyncWindowContext, Context, Entity, EventEmitter, Focusable, SharedString,
    Subscription, Task, WeakEntity, Window,
};
use odist_commands::{System, advice_for, key_for};
use odist_core::edit::extension_value_name;
use odist_core::style::BlockType;
use odist_core::style::Styles;
use odist_core::{EventRef, Id, Node, PageSetup, ResolvedStyles, RunningNames, StyleRef, Text};
use odist_spell::OwnWords;
use odist_store::{
    CopyAs, DOCUMENT_EXTENSION, DocumentStore, PROJECT_FILE_NAME, ProjectStore, RecoveredFile,
    Settings, StoreError, discard_working_copy, files_beside, is_document_name, move_document,
    recover_working_copies, resolved_path, set_journals_aside, without_document_ending,
};
use odist_text::{Fonts, Typesetter};
use odist_workspace::{
    ChapterOrder, ComputerSettings, InstalledExtensions, Panes, Place, ProjectPath, Spelling,
    Switch, chapters_in, remove_unfinished_imports, write_sample_project,
};
use serde_json::Value;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const SPELLING: Spelling = Spelling {
    key: |key| key_for(System::CURRENT, key),
    advice: |text| advice_for(System::CURRENT, text),
};
const NOT_OF_A_PROJECT: &str = "This file does not belong to an Odist project";
const FILES_OF_A_PROJECT: &str =
    "Choose a chapter, whose name ends in “.odist”, or the file “project.odist-project”.";
const NEW_CHAPTER: &str = "Untitled";
const CONTENTS: &str = "Contents";
const PROJECTS_FOLDER: &str = "Odist";
const NAME_RULE: &str =
    "A name can't be empty, start or end with a dot or contain / \\ : * ? \" < > |";
const NOT_IN_NAMES: [char; 9] = ['/', '\\', ':', '*', '?', '"', '<', '>', '|'];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProjectEvent {
    Problem(Problem),
    Message(SharedString),
    ReadyToPrint(PathBuf),
    Named(PathBuf),
    VaultChosen { vault: PathBuf, folder: PathBuf },
    Entered,
    SettingsReady,
    SettingsChanged,
    PreferencesChanged,
    NewWindow(PathBuf, Option<ProjectPath>),
    Finished,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Plan {
    Open(PathBuf, Option<ProjectPath>),
    OpenLast { only_if_wanted: bool },
    Finish,
}

pub(super) struct OpenChapter {
    pub(super) chapter: Entity<Chapter>,
    _events: [Subscription; 2],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtensionCode {
    pub id: String,
    pub name: String,
    pub version: String,
    pub code: String,
}

struct Contents {
    folder: PathBuf,
    panes: Panes,
    look: ProjectLook,
    kept: Option<ProjectStore>,
    order: ChapterOrder,
    extension_values: Settings,
    listed: Vec<ProjectPath>,
    other_types: OtherTypes,
    problem: Option<StoreError>,
}

pub struct Project {
    computer: Arc<Computer>,
    settings: Option<SettingsUser>,
    extension_blocks: Vec<BlockType>,
    extension_code: Arc<[ExtensionCode]>,
    reading_extensions: Option<Task<()>>,
    recent: Vec<PathBuf>,
    pub(super) panes: Panes,
    is_reading: bool,
    entering: Option<PathBuf>,
    bell: Sender<Changed>,
    _listening: Task<()>,
    pub(super) fonts: Fonts,
    folder: Option<PathBuf>,
    look: ProjectLook,
    kept: Option<ProjectStore>,
    creating: Option<Task<()>>,
    is_settings_file_unreadable: bool,
    is_save_problem_told: bool,
    bell_of_project: Sender<()>,
    _listening_to_project: Task<()>,
    found: Vec<ProjectPath>,
    order: ChapterOrder,
    extension_values: Settings,
    listed: Vec<ProjectPath>,
    pub(super) other_types: OtherTypes,
    pub(super) open: Vec<OpenChapter>,
    opening_beside: Vec<PathBuf>,
    current: Option<Entity<Chapter>>,
    awaited: Option<AwaitedPlace>,
    plan: Option<Plan>,
    pub(super) exporting: Option<Exporting>,
    reopening: Option<PathBuf>,
    pub(super) closed_headings: ClosedHeadings,
    pub(super) words: ProjectWords,
}

impl EventEmitter<ProjectEvent> for Project {}

fn is_project_file(file: &Path) -> bool {
    file.file_name() == Some(OsStr::new(PROJECT_FILE_NAME))
}

fn project_holding(file: &Path) -> Option<PathBuf> {
    let own = file.parent()?;
    let mut around = own.ancestors();
    let marked = around.find(|folder| folder.join(PROJECT_FILE_NAME).is_file());
    Some(marked.unwrap_or(own).to_owned())
}

fn listed_in(folder: &Path) -> (Vec<ProjectPath>, OtherTypes) {
    let listed = chapters_in(folder).unwrap_or_default();
    let types = other_types(folder, &listed);
    (listed, types)
}

fn contents_of(
    folder: &Path,
    place: &SettingsPlace,
    on_this_computer: &ComputerSettings,
) -> Result<Contents, StoreError> {
    let folder = &resolved_path(folder)?;
    let listed = chapters_in(folder)?;
    let place = SettingsPlace {
        folder: folder.clone(),
        ..place.clone()
    };
    let (kept, problem) = match place.open() {
        Ok(kept) => (kept, None),
        Err(error) => (None, Some(error)),
    };
    let mut look = ProjectLook::default();
    let mut order = ChapterOrder::default();
    let mut extension_values = Settings::new();
    if let Some(kept) = &kept {
        let settings = kept.settings();
        look.follow(&settings);
        order = project_settings::chapter_order(&settings);
        extension_values = project_settings::extension_values(&settings);
    }
    Ok(Contents {
        folder: folder.clone(),
        panes: on_this_computer
            .view_of(folder)
            .unwrap_or_else(|| Panes::plain(None)),
        look,
        kept,
        order,
        extension_values,
        other_types: other_types(folder, &listed),
        listed,
        problem,
    })
}

fn publish_waiting_changes(path: &Path, work_folder: &Path) -> Result<(), StoreError> {
    let recovered = recover_working_copies(work_folder)?;
    let waiting = recovered.into_iter().find(|file| file.original == path);
    waiting.map_or(Ok(()), |waiting| waiting.outcome.map(|_| ()))
}

fn finish_with_file(path: &Path, computer: &Computer) -> Result<(), StoreError> {
    let work_folder = computer.work_folder();
    publish_waiting_changes(path, &work_folder)?;
    discard_working_copy(path, &work_folder)?;
    if computer.folders.is_shared(path) {
        return Ok(());
    }
    match DocumentStore::open(path) {
        Ok(store) => store.close().map(|_| ()),
        Err(error @ (StoreError::InUse | StoreError::Missing)) => Err(error),
        Err(_) => Ok(()),
    }
}

fn throw_away(path: &Path, computer: &Computer, trash: &dyn Trash) -> Result<(), String> {
    finish_with_file(path, computer).map_err(|error| in_plain_words(&error))?;
    trash.throw_away(path)?;
    let left = files_beside(path);
    left.iter().try_for_each(|file| trash.throw_away(file))
}

fn is_valid_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && !name.ends_with('.')
        && !name
            .chars()
            .any(|c| c.is_control() || NOT_IN_NAMES.contains(&c))
}

fn recovered_text(file: &RecoveredFile) -> String {
    let name = quoted(&file.original);
    match &file.outcome {
        Ok(published) => publication_text(&file.original, published).unwrap_or_else(|| {
            format!("Changes to {name} that had not reached its folder were recovered.")
        }),
        Err(error) => format!(
            "Changes to {name} are safe on this computer, but its folder can't be updated: {}. {}",
            file.original.parent().unwrap_or(&file.original).display(),
            in_plain_words(error)
        ),
    }
}

impl Project {
    pub fn new(
        computer: Arc<Computer>,
        fonts: Fonts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe_self(Self::follow_headings).detach();
        cx.observe_self(Self::follow_words).detach();
        cx.on_app_quit(|project, cx| {
            project.end_at_once(cx);
            async {}
        })
        .detach();
        let (bell, mut rings) = mailbox();
        let listening = cx.spawn(async move |project: WeakEntity<Self>, cx| {
            while let Some(changed) = rings.next().await {
                let heard = project.update(cx, |project, cx| {
                    project.read_recent_projects(cx);
                    project.read_extensions(cx);
                    cx.emit(match changed {
                        Changed::Elsewhere => ProjectEvent::SettingsChanged,
                        Changed::InAnotherWindow => ProjectEvent::PreferencesChanged,
                    });
                });
                if heard.is_err() {
                    return;
                }
            }
        });
        let (bell_of_project, mut rings) = mailbox();
        let listening_to_project = cx.spawn(async move |project: WeakEntity<Self>, cx| {
            while rings.next().await.is_some() {
                if project.update(cx, Self::follow_settings).is_err() {
                    return;
                }
            }
        });
        cx.observe_window_activation(window, |project, window, _| {
            if let Some(kept) = project.kept.as_ref().filter(|_| window.is_window_active()) {
                kept.read_again();
            }
        })
        .detach();
        OpenProjects::add(window.window_handle(), cx.weak_entity(), cx);
        let project = Self {
            computer,
            settings: None,
            extension_blocks: Vec::new(),
            extension_code: Arc::default(),
            reading_extensions: None,
            recent: Vec::new(),
            panes: Panes::plain(None),
            is_reading: false,
            entering: None,
            bell,
            _listening: listening,
            fonts,
            folder: None,
            look: ProjectLook::default(),
            kept: None,
            creating: None,
            is_settings_file_unreadable: false,
            is_save_problem_told: false,
            bell_of_project,
            _listening_to_project: listening_to_project,
            found: Vec::new(),
            order: ChapterOrder::default(),
            extension_values: Settings::new(),
            listed: Vec::new(),
            other_types: OtherTypes::new(),
            open: Vec::new(),
            opening_beside: Vec::new(),
            current: None,
            awaited: None,
            plan: None,
            closed_headings: ClosedHeadings::default(),
            words: ProjectWords::default(),
            exporting: None,
            reopening: None,
        };
        project.open_settings(window, cx);
        project
    }

    fn open_settings(&self, window: &mut Window, cx: &mut Context<Self>) {
        let (computer, bell) = (self.computer.clone(), self.bell.clone());
        let closing = self.computer.clone();
        let opening = cx.background_spawn(async move {
            let (settings, notice) = computer.settings.open(&computer, bell);
            let recent = settings.settings.recent_projects();
            (settings, notice, recent)
        });
        cx.spawn_in(window, async move |project, cx| {
            let (settings, notice, recent) = opening.await;
            let mut opened = Some(settings);
            let used = project.update_in(cx, |project, window, cx| {
                project.settings = opened.take();
                project.read_extensions(cx);
                project.recent = recent;
                if let Some(notice) = notice {
                    let problem = Problem::plain("Preferences", notice.to_string());
                    cx.emit(ProjectEvent::Problem(problem));
                }
                cx.emit(ProjectEvent::SettingsReady);
                project.go_on(window, cx);
                cx.notify();
            });
            if let Some(settings) = opened.filter(|_| used.is_err()) {
                cx.background_spawn(async move { closing.settings.close(settings) })
                    .await;
            }
        })
        .detach();
    }

    fn read_recent_projects(&self, cx: &mut Context<Self>) {
        let Some(settings) = self.shared_settings() else {
            return;
        };
        let reading = cx.background_spawn(async move { settings.recent_projects() });
        cx.spawn(async move |project, cx| {
            let recent = reading.await;
            let _ = project.update(cx, |project, cx| {
                if project.recent != recent {
                    project.recent = recent;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn documents_folder(&self) -> PathBuf {
        self.computer.folders.documents()
    }

    pub fn data_folder(&self) -> PathBuf {
        self.computer.folders.data()
    }

    pub fn extension_blocks(&self) -> &[BlockType] {
        &self.extension_blocks
    }

    pub const fn extension_code(&self) -> &Arc<[ExtensionCode]> {
        &self.extension_code
    }

    pub fn block_types(&self) -> Vec<BlockType> {
        let own = self.styles().blocks.iter().cloned();
        own.chain(self.extension_blocks.iter().cloned()).collect()
    }

    pub fn read_extensions(&mut self, cx: &mut Context<Self>) {
        let Some(settings) = self.shared_settings() else {
            return;
        };
        let installed = InstalledExtensions::in_folder(&self.data_folder());
        let reading = cx.background_spawn(async move { settings.used_extensions(&installed) });
        self.reading_extensions = Some(cx.spawn(async move |project, cx| {
            let mut blocks = Vec::new();
            let mut code = Vec::new();
            for package in reading.await {
                blocks.extend(package.blocks);
                code.extend(package.code.map(|code| ExtensionCode {
                    id: package.id,
                    name: package.name,
                    version: package.version,
                    code,
                }));
            }
            let _ = project.update(cx, |project, cx| {
                if project.extension_blocks != blocks || *project.extension_code != *code {
                    project.extension_blocks = blocks;
                    project.extension_code = code.into();
                    cx.notify();
                }
            });
        }));
    }

    pub fn settings(&self) -> Option<&ComputerSettings> {
        self.settings.as_ref().map(|user| &*user.settings)
    }

    fn shared_settings(&self) -> Option<Arc<ComputerSettings>> {
        self.settings.as_ref().map(|user| user.settings.clone())
    }

    pub fn tell_other_windows(&self) {
        if let Some(user) = &self.settings {
            self.computer.settings.tell_others(user);
        }
    }

    pub(super) fn folder_shown_or_awaited(&self) -> Option<&Path> {
        match &self.plan {
            Some(Plan::Open(folder, _)) => Some(folder),
            Some(Plan::Finish) => None,
            _ => self.entering.as_deref().or(self.folder.as_deref()),
        }
    }

    pub fn is_busy(&self) -> bool {
        self.settings.is_none() || self.plan.is_some() || self.is_reading
    }

    pub fn recover(&self, cx: &mut Context<Self>) {
        let work_folder = self.computer.work_folder();
        let projects = self.projects_folder();
        let recovering = cx.background_spawn(async move {
            remove_unfinished_imports(&projects);
            recover_working_copies(&work_folder)
        });
        cx.spawn(async move |project, cx| {
            let recovered = recovering.await.unwrap_or_default();
            let texts: Vec<String> = recovered.iter().map(recovered_text).collect();
            if !texts.is_empty() {
                let problem = Problem::plain("Changes from last time", texts.join("\n"));
                let _ = project.update(cx, |_, cx| cx.emit(ProjectEvent::Problem(problem)));
            }
        })
        .detach();
    }

    pub fn folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    pub fn forget_recent(&mut self, project: &Path, cx: &mut Context<Self>) {
        if let Some(settings) = self.settings() {
            settings.forget_project(project);
        }
        self.recent.retain(|recent| recent != project);
        self.read_recent_projects(cx);
        cx.notify();
    }

    pub fn recent_projects(&self) -> &[PathBuf] {
        &self.recent
    }

    pub fn current(&self) -> Option<&Entity<Chapter>> {
        self.current.as_ref()
    }

    pub fn chapters(&self) -> &[ProjectPath] {
        &self.listed
    }

    pub fn chapter_named(&self, name: &str) -> Option<ProjectPath> {
        let wanted = without_document_ending(name);
        let find = |is_same: &dyn Fn(&str) -> bool| {
            let mut chapters = self.listed.iter();
            chapters.find(|chapter| {
                is_same(chapter.title()) || is_same(without_document_ending(chapter.as_str()))
            })
        };
        let lower = wanted.to_lowercase();
        find(&|name| name == wanted)
            .or_else(|| find(&|name| name.to_lowercase() == lower))
            .cloned()
    }

    pub fn path_of(&self, chapter: &ProjectPath) -> Option<PathBuf> {
        Some(chapter.inside(self.folder.as_deref()?))
    }

    pub fn chapter_at(&self, path: &Path, cx: &App) -> Option<Entity<Chapter>> {
        let open = self.open.iter().map(|open| &open.chapter);
        open.into_iter()
            .find(|chapter| chapter.read(cx).path() == path)
            .cloned()
    }

    pub fn place_of(&self, path: &Path) -> Option<ProjectPath> {
        ProjectPath::of(self.folder.as_deref()?, path)
    }

    pub fn current_place(&self, cx: &App) -> Option<ProjectPath> {
        self.place_of(self.current.as_ref()?.read(cx).path())
    }

    pub fn is_open(&self, chapter: &ProjectPath, cx: &App) -> bool {
        let path = self.path_of(chapter);
        path.is_some_and(|path| self.chapter_at(&path, cx).is_some())
    }

    fn arrange(&mut self, cx: &mut Context<Self>) {
        self.listed = self.order.arranged(self.found.clone());
        cx.notify();
    }

    fn order_chapters(&mut self, order: ChapterOrder, cx: &mut Context<Self>) {
        if self.order == order || !self.can_change_look() {
            return;
        }
        self.order = order;
        self.arrange(cx);
        match &self.kept {
            Some(kept) => project_settings::keep_chapter_order(kept, &self.order),
            None => self.create_settings(cx),
        }
    }

    pub fn can_put_chapter(&self, item: &str, next_to: &str, place: Place) -> bool {
        let moved = self.order.after_moving(&self.listed, item, next_to, place);
        self.can_change_look() && moved.is_some()
    }

    pub fn put_chapter(&mut self, item: &str, next_to: &str, place: Place, cx: &mut Context<Self>) {
        let moved = self.order.after_moving(&self.listed, item, next_to, place);
        if let Some(order) = moved {
            self.order_chapters(order, cx);
        }
    }

    pub fn can_step_chapter(&self, item: &str, place: Place) -> bool {
        let moved = self.order.after_stepping(&self.listed, item, place);
        self.can_change_look() && moved.is_some()
    }

    pub fn step_chapter(&mut self, item: &str, place: Place, cx: &mut Context<Self>) {
        if let Some(order) = self.order.after_stepping(&self.listed, item, place) {
            self.order_chapters(order, cx);
        }
    }

    fn rename_in_order(&mut self, from: &Path, to: &Path, cx: &mut Context<Self>) {
        if let Some((from, to)) = self.place_of(from).zip(self.place_of(to)) {
            self.order_chapters(self.order.after_renaming(&from, &to), cx);
        }
    }

    pub fn list_again(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.folder.clone() else {
            return;
        };
        self.closed_headings.forget();
        self.words.forget();
        let listing = cx.background_spawn(async move { (listed_in(&folder), folder) });
        cx.spawn(async move |project, cx| {
            let ((listed, other_types), folder) = listing.await;
            let _ = project.update(cx, |project, cx| {
                if project.folder.as_ref() == Some(&folder) {
                    if project.found != listed || project.other_types != other_types {
                        project.other_types = other_types;
                        project.found = listed;
                        project.arrange(cx);
                    }
                    project.follow_headings(cx);
                    project.follow_words(cx);
                }
            });
        })
        .detach();
    }

    pub fn open_file(&mut self, file: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let file = std::path::absolute(&file).unwrap_or(file);
        let Some(folder) = project_holding(&file) else {
            return;
        };
        let chapter = ProjectPath::of(&folder, &file).filter(|_| is_document_name(&file));
        self.open_in_a_window(folder, chapter, window, cx);
    }

    pub fn open_folder(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.open_in_a_window(folder, None, window, cx);
    }

    pub(super) fn open_in_a_window(
        &mut self,
        folder: PathBuf,
        chapter: Option<ProjectPath>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some((other, project)) = OpenProjects::showing(&folder, cx.entity_id(), cx) {
            let _ = cx.update_window(other, |_, window, cx| {
                window.activate_window();
                project.update(cx, |project, cx| project.come_forward(chapter, window, cx));
            });
            return;
        }
        let shown = self.folder_shown_or_awaited();
        let is_free = shown.is_none_or(|shown| is_same_folder(shown, &folder));
        if is_free || !OpenProjects::has_begun(cx) {
            self.follow(Plan::Open(folder, chapter), window, cx);
        } else {
            cx.emit(ProjectEvent::NewWindow(folder, chapter));
        }
    }

    fn come_forward(
        &mut self,
        chapter: Option<ProjectPath>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(Plan::Open(_, wanted)) = &mut self.plan {
            *wanted = chapter.or(wanted.take());
            return;
        }
        cx.emit(ProjectEvent::Entered);
        if let Some(chapter) = chapter {
            self.open_chapter(&chapter, window, cx);
        }
    }

    pub fn open_last(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.follow(
            Plan::OpenLast {
                only_if_wanted: false,
            },
            window,
            cx,
        );
    }

    pub fn open_last_if_wanted(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.follow(
            Plan::OpenLast {
                only_if_wanted: true,
            },
            window,
            cx,
        );
    }

    pub fn finish(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.follow(Plan::Finish, window, cx);
    }

    fn follow(&mut self, plan: Plan, window: &mut Window, cx: &mut Context<Self>) {
        let is_busy = self.plan.is_some();
        self.plan = Some(plan);
        if !is_busy {
            self.go_on(window, cx);
        }
    }

    fn go_on(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.plan.is_none() || self.settings.is_none() {
            return;
        }
        if let Some(open) = self.open.last() {
            let path = open.chapter.read(cx).path().to_owned();
            self.close_chapter(&path, window, cx);
            return;
        }
        match self.plan.take() {
            Some(Plan::Finish) => {
                self.close_settings(cx);
            }
            Some(Plan::Open(folder, chapter)) => self.show_folder(folder, chapter, window, cx),
            Some(Plan::OpenLast { only_if_wanted }) => {
                let shows_start = self
                    .settings()
                    .is_some_and(|settings| settings.is_on(Switch::WelcomeScreen));
                let last = self.recent.first().cloned();
                if let Some(folder) = last.filter(|_| !(only_if_wanted && shows_start)) {
                    self.show_folder(folder, None, window, cx);
                }
                cx.notify();
            }
            None => {}
        }
    }

    fn close_settings(&mut self, cx: &mut Context<Self>) {
        let settings = self.settings.take();
        let computer = self.computer.clone();
        let creating = self.creating.take();
        cx.spawn(async move |project, cx| {
            if let Some(creating) = creating {
                creating.await;
            }
            let kept = project.update(cx, |project, _| project.take_kept());
            cx.background_spawn(async move {
                if let Ok(Some((kept, folder))) = kept {
                    project_settings::close(kept, &folder);
                }
                if let Some(settings) = settings {
                    computer.settings.close(settings);
                }
            })
            .await;
            let _ = project.update(cx, |_, cx| cx.emit(ProjectEvent::Finished));
        })
        .detach();
    }

    fn show_folder(
        &mut self,
        folder: PathBuf,
        wanted: Option<ProjectPath>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let place = self.settings_place(folder.clone());
        let Some(settings) = self.shared_settings() else {
            return;
        };
        self.is_reading = true;
        self.entering = Some(folder.clone());
        let creating = self.creating.take();
        cx.spawn_in(window, async move |project, cx| {
            if let Some(creating) = creating {
                creating.await;
            }
            let former = project.update(cx, |project, _| project.take_kept());
            let reading = cx.background_spawn(async move {
                let former = former.ok().flatten().map(|(kept, folder)| {
                    project_settings::close(kept, &folder);
                    folder
                });
                let contents = contents_of(&place.folder, &place, &settings);
                let is_staying = contents.is_err();
                let kept_again = former.filter(|_| is_staying).and_then(|folder| {
                    let place = SettingsPlace { folder, ..place };
                    place.open().ok().flatten()
                });
                (contents, kept_again)
            });
            let (contents, kept_again) = reading.await;
            let _ = project.update_in(cx, |project, window, cx| {
                project.is_reading = false;
                project.entering = None;
                project.kept = kept_again;
                cx.notify();
                match contents {
                    Ok(contents) => project.enter(contents, wanted, window, cx),
                    Err(error) => {
                        let title = format!("The project “{}” can't be opened", title(&folder));
                        let problem = Problem::plain(title, in_plain_words(&error));
                        cx.emit(ProjectEvent::Problem(problem));
                    }
                }
            });
        })
        .detach();
    }

    fn enter(
        &mut self,
        contents: Contents,
        wanted: Option<ProjectPath>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let folder = contents.folder;
        if let Some(settings) = self.settings() {
            settings.remember_project(&folder);
        }
        self.read_recent_projects(cx);
        self.panes = contents.panes;
        self.look = contents.look;
        self.kept = contents.kept;
        self.is_save_problem_told = false;
        self.is_settings_file_unreadable = contents.problem.is_some();
        self.order = contents.order;
        self.extension_values = contents.extension_values;
        self.words.start_over();
        self.found = contents.listed;
        self.other_types = contents.other_types;
        self.listed = self.order.arranged(self.found.clone());
        if let Some(error) = contents.problem {
            let title = format!("The settings of “{}” can't be read", title(&folder));
            let text = format!(
                "{} The chapters are shown with the usual styles.",
                in_plain_words(&error)
            );
            cx.emit(ProjectEvent::Problem(Problem::plain(title, text)));
        }
        let chapter = wanted
            .or_else(|| self.panes.active_chapter().cloned())
            .filter(|chapter| self.listed.contains(chapter))
            .or_else(|| self.text_chapters().next().cloned());
        self.folder = Some(folder);
        cx.emit(ProjectEvent::Entered);
        cx.notify();
        self.opening_beside.clear();
        if let Some(chapter) = chapter {
            self.panes.show(chapter.clone());
            self.open_chapter(&chapter, window, cx);
        }
        self.open_other_panes(window, cx);
    }

    pub(super) fn open_beside(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_active = self.panes.active_chapter() == self.place_of(&path).as_ref();
        if is_active || self.opening_beside.contains(&path) || self.chapter_at(&path, cx).is_some()
        {
            return;
        }
        self.opening_beside.push(path.clone());
        let computer = self.computer.clone();
        let file = path.clone();
        let opening = cx.background_spawn(async move { computer.open(&file) });
        cx.spawn_in(window, async move |project, cx| {
            let opened = opening.await;
            let _ = project.update_in(cx, |project, window, cx| {
                project.add_beside(path, opened, window, cx);
            });
        })
        .detach();
    }

    fn add_beside(
        &mut self,
        path: PathBuf,
        opened: Result<Opened, StoreError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let awaited = self.opening_beside.iter().position(|known| *known == path);
        let Some(place) = self.place_of(&path).filter(|_| awaited.is_some()) else {
            return;
        };
        self.opening_beside.retain(|known| *known != path);
        if self.panes.active_chapter() == Some(&place) {
            self.add(path, opened, window, cx);
            return;
        }
        let made = opened.and_then(|Opened { store, notes }| {
            self.make_chapter(path.clone(), store, window, cx)?;
            Ok(notes)
        });
        match made {
            Ok(notes) => self.tell_about_opening(&path, &notes, cx),
            Err(error) => {
                self.panes.close_chapter(&place, None);
                self.keep_view();
                cx.emit(ProjectEvent::Problem(Problem::not_opened(&path, &error)));
            }
        }
        self.arrange_views(window, cx);
        cx.notify();
    }

    pub fn open_chapter(
        &mut self,
        chapter: &ProjectPath,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(path) = self.path_of(chapter) {
            self.open_path(path, window, cx);
        }
    }

    pub(super) fn work_folder(&self) -> PathBuf {
        self.computer.work_folder()
    }

    pub(super) fn open_path(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.open_with(path, |computer, path| computer.open(path), window, cx);
    }

    fn open_with(
        &mut self,
        path: PathBuf,
        open: impl FnOnce(&Computer, &Path) -> Result<Opened, StoreError> + Send + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.reopening = None;
        if let Some(chapter) = self.chapter_at(&path, cx) {
            if chapter.read(cx).is_closing() {
                self.reopening = Some(path);
            } else {
                self.show(Some(chapter), window, cx);
            }
            return;
        }
        if self.opening_beside.contains(&path) {
            if let Some(place) = self.place_of(&path) {
                self.panes.show(place);
            }
            return;
        }
        let computer = self.computer.clone();
        let file = path.clone();
        let opening = cx.background_spawn(async move { open(&computer, &file) });
        cx.spawn_in(window, async move |project, cx| {
            let opened = opening.await;
            let _ = project.update_in(cx, |project, window, cx| {
                project.add(path, opened, window, cx);
            });
        })
        .detach();
    }

    pub(super) fn add(
        &mut self,
        path: PathBuf,
        opened: Result<Opened, StoreError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.place_of(&path).is_none() {
            return;
        }
        if let Some(chapter) = self.chapter_at(&path, cx) {
            self.show(Some(chapter), window, cx);
            return;
        }
        let shown = opened.and_then(|Opened { store, notes }| {
            let chapter = self.make_chapter(path.clone(), store, window, cx)?;
            Ok((chapter, notes))
        });
        match shown {
            Ok((chapter, notes)) => {
                self.show(Some(chapter), window, cx);
                self.tell_about_opening(&path, &notes, cx);
            }
            Err(error) => {
                self.awaited = None;
                cx.emit(ProjectEvent::Problem(Problem::not_opened(&path, &error)));
            }
        }
        self.list_again(cx);
    }

    fn tell_about_opening(&self, path: &Path, notes: &OpeningNotes, cx: &mut Context<Self>) {
        if let Some(text) = opening_text(path, notes) {
            cx.emit(ProjectEvent::Message(text.into()));
        }
        if let Some(problem) = opening_problem(path, notes) {
            cx.emit(ProjectEvent::Problem(problem));
        }
    }

    fn make_chapter(
        &mut self,
        path: PathBuf,
        store: DocumentStore,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Entity<Chapter>, StoreError> {
        let settings = self.settings();
        let author = settings.map_or_else(Id::generate, |settings| settings.author_id());
        let look = ChapterLook {
            styles: self.look.styles.clone(),
            written: self.look.shared_written(),
            setup: self.look.setup.clone(),
            names: self.running_names(&path),
            typesetter: Typesetter::new(self.fonts.clone()),
            author,
        };
        let chapter = Chapter::open(path, store, look, self.computer.clone(), window, cx)?;
        let events = [
            cx.observe(&chapter, |_, _, cx| cx.notify()),
            cx.subscribe(&chapter, |_, chapter, event: &ChapterEvent, cx| {
                cx.emit(match event {
                    ChapterEvent::Message(text) => ProjectEvent::Message(text.clone()),
                    ChapterEvent::Disappeared => {
                        ProjectEvent::Problem(Problem::gone(chapter.read(cx).path()))
                    }
                });
            }),
        ];
        self.open.push(OpenChapter {
            chapter: chapter.clone(),
            _events: events,
        });
        Ok(chapter)
    }

    pub(super) fn show(
        &mut self,
        chapter: Option<Entity<Chapter>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.current = chapter;
        if let Some(place) = self.current_place(cx) {
            self.panes.show(place);
            self.keep_view();
        }
        self.arrange_views(window, cx);
        if let Some(chapter) = &self.current {
            let focus = chapter.read(cx).view().focus_handle(cx);
            window.focus(&focus, cx);
        }
        let current = self.current.as_ref();
        let file = current.map(|chapter| chapter.read(cx).path().to_owned());
        let awaited = self
            .awaited
            .take_if(|awaited| Some(&awaited.file) == file.as_ref());
        if let Some(awaited) = awaited {
            self.go_to(awaited.selection, window, cx);
        }
        cx.notify();
    }

    pub(super) fn keep_view(&self) {
        if let Some((folder, settings)) = self.folder.as_deref().zip(self.settings()) {
            settings.keep_view(folder, &self.panes);
        }
    }

    pub fn step(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let place = self.current_place(cx);
        let texts: Vec<&ProjectPath> = self.text_chapters().collect();
        let position = texts.iter().position(|text| Some(*text) == place.as_ref());
        let next = match (position, forward) {
            (Some(position), true) => texts.get(position + 1).or(texts.first()),
            (Some(position), false) => texts[..position].last().or(texts.last()),
            (None, true) => texts.first(),
            (None, false) => texts.last(),
        };
        if let Some(next) = next.copied().cloned() {
            self.open_chapter(&next, window, cx);
        }
    }

    pub fn open_number(&mut self, number: usize, window: &mut Window, cx: &mut Context<Self>) {
        let chapter = self.listed.get(number).or(self.listed.last()).cloned();
        if let Some(chapter) = chapter {
            self.open_chapter(&chapter, window, cx);
        }
    }

    pub fn save_now(&mut self, cx: &mut Context<Self>) {
        if let Some(chapter) = &self.current {
            chapter.update(cx, |chapter, cx| chapter.save_now(cx));
        }
    }

    fn neighbour_of(&self, path: &Path, cx: &App) -> Option<Entity<Chapter>> {
        let place = self.place_of(path)?;
        let position = self.listed.iter().position(|listed| *listed == place)?;
        let (before, after) = self.listed.split_at(position);
        let mut near: Vec<(usize, &ProjectPath)> = before.iter().rev().enumerate().collect();
        near.extend(after.iter().skip(1).enumerate());
        near.sort_by_key(|(distance, _)| *distance);
        near.into_iter()
            .find_map(|(_, chapter)| self.chapter_at(&self.path_of(chapter)?, cx))
    }

    pub fn close_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(chapter) = &self.current {
            let path = chapter.read(cx).path().to_owned();
            self.close_chapter(&path, window, cx);
        }
    }

    fn close_chapter(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Some(chapter) = self.chapter_at(path, cx) else {
            return;
        };
        if chapter.read(cx).is_closing() {
            return;
        }
        let closing = chapter.update(cx, |chapter, cx| chapter.close(cx));
        cx.spawn_in(window, async move |project, cx| {
            let ended = closing.await;
            let _ = project.update_in(cx, |project, window, cx| {
                let path = chapter.read(cx).path().to_owned();
                match ended {
                    Ended::Saved | Ended::OnThisComputerOnly(_) => {
                        project.remove(&chapter, window, cx);
                        project.go_on(window, cx);
                        if project
                            .reopening
                            .take_if(|wanted| *wanted == path)
                            .is_some()
                        {
                            project.open_path(path, window, cx);
                        }
                    }
                    Ended::Gone => project.stop(Problem::gone(&path), chapter, window, cx),
                    Ended::NotSaved(error) => {
                        project.stop(Problem::unsaved(&path, &error), chapter, window, cx);
                    }
                }
            });
        })
        .detach();
    }

    fn stop(
        &mut self,
        problem: Problem,
        chapter: Entity<Chapter>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show(Some(chapter), window, cx);
        cx.emit(ProjectEvent::Problem(problem));
    }

    fn remove(&mut self, chapter: &Entity<Chapter>, window: &mut Window, cx: &mut Context<Self>) {
        self.open.retain(|open| open.chapter != *chapter);
        let was_current = self.current.as_ref() == Some(chapter);
        if was_current {
            self.current = None;
        }
        let closed = self.place_of(chapter.read(cx).path());
        if let Some(closed) = closed.filter(|_| self.plan.is_none()) {
            let neighbour = self.neighbour_of(chapter.read(cx).path(), cx);
            let next = neighbour.and_then(|next| self.place_of(next.read(cx).path()));
            self.panes.close_chapter(&closed, next);
            self.keep_view();
            if was_current {
                self.show_active_pane(window, cx);
            } else {
                self.arrange_views(window, cx);
            }
        }
        cx.notify();
    }

    pub fn apply(&mut self, remedy: Remedy, window: &mut Window, cx: &mut Context<Self>) {
        match remedy {
            Remedy::None => {}
            Remedy::KeepOpen => self.plan = None,
            Remedy::OpenAgain(path) => self.open_path(path, window, cx),
            Remedy::OpenWithoutJournal(path) => self.open_with(
                path,
                |computer, path| {
                    set_journals_aside(path)?;
                    computer.open(path)
                },
                window,
                cx,
            ),
            Remedy::Rescue(path) => self.rescue(path, window, cx),
            Remedy::SaveCopy(path) => self.save_copy_and_close(&path, window, cx),
            Remedy::PutBack(path) => self.put_back(&path, window, cx),
            Remedy::ThrowAway(path) => self.delete_chapter(path, window, cx),
            Remedy::Discard(path) => {
                if let Some(chapter) = self.chapter_at(&path, cx) {
                    self.remove(&chapter, window, cx);
                    self.list_again(cx);
                    self.go_on(window, cx);
                }
            }
        }
    }

    fn put_back(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Some(chapter) = self.chapter_at(path, cx) else {
            return;
        };
        let putting = chapter.update(cx, |chapter, cx| chapter.put_back(cx));
        cx.spawn_in(window, async move |project, cx| {
            let put_back = putting.await;
            let _ = project.update_in(cx, |project, window, cx| {
                let path = chapter.read(cx).path().to_owned();
                match put_back {
                    Ok(missing) => {
                        tell_about_copy(&path, &missing, cx);
                        project.list_again(cx);
                        project.go_on(window, cx);
                    }
                    Err(error) => {
                        project.stop(Problem::unsaved(&path, &error), chapter, window, cx);
                    }
                }
            });
        })
        .detach();
    }

    fn save_copy_and_close(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let copying = self.copy(path, window, cx);
        cx.spawn_in(window, async move |project, cx| {
            let copied = copying.await;
            let _ = project.update_in(cx, |project, window, cx| {
                let Some((chapter, copied_head)) = copied else {
                    project.plan = None;
                    return;
                };
                let is_leaving = project.plan.is_some();
                let is_unsaved = chapter.read(cx).state() != SaveState::Saved;
                let is_complete = chapter.read(cx).head(cx) == copied_head;
                if (is_leaving || is_unsaved) && is_complete {
                    project.remove(&chapter, window, cx);
                }
                project.go_on(window, cx);
            });
        })
        .detach();
    }

    pub fn save_copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(chapter) = &self.current {
            let path = chapter.read(cx).path().to_owned();
            self.copy(&path, window, cx).detach();
        }
    }

    fn copy(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Option<(Entity<Chapter>, Option<EventRef>)>> {
        let Some(chapter) = self.chapter_at(path, cx) else {
            return Task::ready(None);
        };
        let documents = self.computer.folders.documents();
        let folder = path.parent().filter(|folder| folder.is_dir());
        let folder = folder.map_or(documents, Path::to_owned);
        let name = format!("{} copy.{DOCUMENT_EXTENSION}", name_of(path));
        let choosing = dialogs(cx).choose_new_path(&folder, &name, cx);
        cx.spawn_in(window, async move |project, cx| {
            let target = chosen(choosing.await, &project, cx)?;
            let target = with_extension(target);
            let to = target.clone();
            let (copying, head) = chapter.update(cx, |chapter, cx| {
                (
                    chapter.copy_to(to, CopyAs::SameChapter, cx),
                    chapter.head(cx),
                )
            });
            let copied = copying.await;
            let is_copied = copied.is_ok();
            let _ = project.update(cx, |project, cx| match copied {
                Ok(missing) => {
                    cx.emit(ProjectEvent::Message(
                        format!("A copy was saved as {}.", target.display()).into(),
                    ));
                    tell_about_copy(&target, &missing, cx);
                    project.list_again(cx);
                }
                Err(error) => cx.emit(ProjectEvent::Problem(Problem::plain(
                    "The copy was not saved",
                    in_plain_words(&error),
                ))),
            });
            is_copied.then_some((chapter, head))
        })
    }

    pub fn author_name(&self) -> String {
        let settings = self.settings();
        settings
            .map(ComputerSettings::author_name)
            .unwrap_or_default()
    }

    pub fn create_chapter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let empty = vec![Node::paragraph(Text::plain(""))];
        self.create_with((NEW_CHAPTER, empty), true, window, cx);
    }

    pub fn create_contents(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let nodes = vec![
            Node::paragraph(Text::plain(CONTENTS)).styled(StyleRef::Title),
            Node::contents_of_project(),
            Node::paragraph(Text::plain("")),
        ];
        self.create_with((CONTENTS, nodes), false, window, cx);
    }

    fn create_with(
        &mut self,
        (name, nodes): (&'static str, Vec<Node>),
        is_named_next: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(folder) = self.folder.clone() else {
            return;
        };
        let computer = self.computer.clone();
        let author = self.author_name();
        let creating = cx.background_spawn(async move {
            let path = free_chapter(&folder, name);
            let created =
                document_of(nodes, &author).and_then(|blank| computer.create(&path, &blank, &[]));
            (path, created)
        });
        cx.spawn_in(window, async move |project, cx| {
            let (path, created) = creating.await;
            let _ = project.update_in(cx, |project, window, cx| match created {
                Ok(store) => {
                    let notes = OpeningNotes::default();
                    let opened = Ok(Opened { store, notes });
                    project.add(path.clone(), opened, window, cx);
                    if is_named_next {
                        cx.emit(ProjectEvent::Named(path));
                    }
                }
                Err(error) => cx.emit(ProjectEvent::Problem(Problem::plain(
                    "The chapter was not created",
                    in_plain_words(&error),
                ))),
            });
        })
        .detach();
    }

    pub fn duplicate_chapter(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(folder) = path.parent().map(Path::to_owned) else {
            return;
        };
        let target = free_chapter(&folder, &format!("{} copy", name_of(&path)));
        let to = target.clone();
        let original = path.clone();
        let computer = self.computer.clone();
        let copying = match self.chapter_at(&path, cx) {
            Some(chapter) => chapter.update(cx, |chapter, cx| {
                chapter.copy_to(to, CopyAs::NewChapter, cx)
            }),
            None => cx.background_spawn(async move {
                let store = computer.open(&path)?.store;
                let document = CopyAs::NewChapter.document(store.document());
                let copied = store.save_copy(&to, &document, &[]);
                store.close()?;
                copied
            }),
        };
        let computer = self.computer.clone();
        cx.spawn_in(window, async move |project, cx| {
            let copied = copying.await;
            let path = target.clone();
            let opened = match copied {
                Ok(missing) => {
                    let opening = cx.background_spawn(async move { computer.open(&path) });
                    opening.await.map(|opened| (opened, missing))
                }
                Err(error) => Err(error),
            };
            let _ = project.update_in(cx, |project, window, cx| match opened {
                Ok((opened, missing)) => {
                    let original = project.place_of(&original);
                    if let Some((original, copy)) = original.zip(project.place_of(&target)) {
                        project.order_chapters(project.order.with_copy(&original, &copy), cx);
                    }
                    project.list_again(cx);
                    project.add(target.clone(), Ok(opened), window, cx);
                    tell_about_copy(&target, &missing, cx);
                    cx.emit(ProjectEvent::Named(target));
                }
                Err(error) => cx.emit(ProjectEvent::Problem(Problem::plain(
                    "The chapter was not duplicated",
                    in_plain_words(&error),
                ))),
            });
        })
        .detach();
    }

    pub fn rename(
        &mut self,
        path: &Path,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), String>> {
        let name = without_document_ending(name.trim()).trim_end();
        if name == name_of(path) {
            return Task::ready(Ok(()));
        }
        if !is_valid_name(name) {
            return Task::ready(Err(NAME_RULE.into()));
        }
        let chapter = self.chapter_at(path, cx);
        if chapter
            .as_ref()
            .is_some_and(|chapter| chapter.read(cx).is_closing())
        {
            return Task::ready(Err("The chapter is being closed. Try again.".into()));
        }
        let extension = path
            .extension()
            .map(|extension| extension.to_string_lossy());
        let extension = extension.as_deref().unwrap_or(DOCUMENT_EXTENSION);
        let target = path.with_file_name(format!("{name}.{extension}"));
        let lower = |path: &Path| path.to_string_lossy().to_lowercase();
        let is_taken = target.symlink_metadata().is_ok();
        if is_taken && lower(&target) != lower(path) {
            return Task::ready(Err(format!("A chapter called “{name}” already exists.")));
        }
        let Some(chapter) = chapter else {
            return self.move_closed(path.to_owned(), target, cx);
        };
        let former = path.to_owned();
        let moving = chapter.update(cx, |chapter, cx| chapter.move_to(target, cx));
        cx.spawn_in(window, async move |project, cx| {
            let ended = moving.await;
            let _ = project.update_in(cx, |project, window, cx| {
                let now = chapter.read(cx).path().to_owned();
                project.rename_in_panes(&former, &now);
                project.show_look(cx);
                project.rename_in_order(&former, &now, cx);
                if project.current.as_ref() == Some(&chapter) {
                    project.show(Some(chapter), window, cx);
                }
                project.list_again(cx);
            });
            match ended {
                Ended::Saved | Ended::OnThisComputerOnly(_) => Ok(()),
                Ended::Gone => Err(in_plain_words(&StoreError::Missing)),
                Ended::NotSaved(error) => Err(in_plain_words(&error)),
            }
        })
    }

    fn delete_chapter(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let chapter = self.chapter_at(&path, cx);
        if let Some(chapter) = &chapter
            && chapter.read(cx).is_closing()
        {
            return;
        }
        let closing = chapter.map(|chapter| {
            let closing = chapter.update(cx, |chapter, cx| chapter.close(cx));
            (chapter, closing)
        });
        let (computer, trash) = (self.computer.clone(), trash(cx));
        cx.spawn_in(window, async move |project, cx| {
            if let Some((chapter, closing)) = closing {
                let ended = closing.await;
                let is_safe = project.update_in(cx, |project, window, cx| {
                    let problem = match ended {
                        Ended::Saved => {
                            project.remove(&chapter, window, cx);
                            return true;
                        }
                        Ended::OnThisComputerOnly(error) => {
                            project.remove(&chapter, window, cx);
                            let problem = Problem::not_deleted(&path, in_plain_words(&error));
                            cx.emit(ProjectEvent::Problem(problem));
                            return false;
                        }
                        Ended::Gone => Problem::gone(&path),
                        Ended::NotSaved(error) => Problem::unsaved(&path, &error),
                    };
                    project.stop(problem, chapter, window, cx);
                    false
                });
                if !is_safe.unwrap_or(false) {
                    return;
                }
            }
            let file = path.clone();
            let deleting =
                cx.background_spawn(async move { throw_away(&file, &computer, trash.as_ref()) });
            let deleted = deleting.await;
            let _ = project.update(cx, |project, cx| {
                if let Err(reason) = deleted {
                    cx.emit(ProjectEvent::Problem(Problem::not_deleted(&path, reason)));
                }
                project.list_again(cx);
            });
        })
        .detach();
    }

    fn rename_in_panes(&mut self, from: &Path, to: &Path) {
        if let Some((from, to)) = self.place_of(from).zip(self.place_of(to)) {
            self.panes.rename(&from, &to);
            self.keep_view();
        }
    }

    fn move_closed(
        &self,
        path: PathBuf,
        target: PathBuf,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), String>> {
        let work_folder = self.computer.work_folder();
        let moving = cx.background_spawn(async move {
            publish_waiting_changes(&path, &work_folder)?;
            move_document(&path, &target)?;
            Ok::<_, StoreError>((path, target))
        });
        cx.spawn(async move |project, cx| {
            let moved = moving.await;
            let _ = project.update(cx, |project, cx| {
                if let Ok((from, to)) = &moved {
                    project.rename_in_order(from, to, cx);
                }
                project.list_again(cx);
            });
            moved.map(|_| ()).map_err(|error| in_plain_words(&error))
        })
    }

    pub fn choose_project_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let choosing = dialogs(cx).choose_file("Open", cx);
        cx.spawn_in(window, async move |project, cx| {
            let file = chosen(choosing.await, &project, cx)?;
            let opened = project.update_in(cx, |project, window, cx| {
                if is_document_name(&file) || is_project_file(&file) {
                    project.open_file(file, window, cx);
                } else {
                    let problem = Problem::plain(NOT_OF_A_PROJECT, FILES_OF_A_PROJECT);
                    cx.emit(ProjectEvent::Problem(problem));
                }
            });
            opened.ok()
        })
        .detach();
    }

    pub fn choose_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let choosing = dialogs(cx).choose_folder("Open", cx);
        cx.spawn_in(window, async move |project, cx| {
            let folder = chosen(choosing.await, &project, cx)?;
            let opened = project.update_in(cx, |project, window, cx| {
                project.open_folder(folder, window, cx);
            });
            opened.ok()
        })
        .detach();
    }

    pub fn create_project(
        &mut self,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let folder = self.folder_for_new(name)?;
        let creating = folder.clone();
        let author = self.author_name();
        let created = cx.background_spawn(async move {
            fs::create_dir_all(&creating)?;
            let path = free_chapter(&creating, NEW_CHAPTER);
            DocumentStore::create(&path, &blank_document(&author)?, &[])?.close()
        });
        cx.spawn_in(window, async move |project, cx| {
            let created = created.await;
            let _ = project.update_in(cx, |project, window, cx| match created {
                Ok(_) => project.open_folder(folder, window, cx),
                Err(error) => cx.emit(ProjectEvent::Problem(Problem::plain(
                    "The project was not created",
                    in_plain_words(&error),
                ))),
            });
        })
        .detach();
        Ok(())
    }

    pub(super) fn folder_for_new(&self, name: &str) -> Result<PathBuf, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Type a name for the project.".into());
        }
        if !is_valid_name(name) {
            return Err(NAME_RULE.into());
        }
        let folder = self.projects_folder().join(name);
        if folder.symlink_metadata().is_ok() {
            return Err(format!("A project called “{name}” already exists."));
        }
        Ok(folder)
    }

    pub(super) fn projects_folder(&self) -> PathBuf {
        self.computer.folders.documents().join(PROJECTS_FOLDER)
    }

    pub fn open_sample(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let projects = self.projects_folder();
        let writing = cx.background_spawn(async move { write_sample_project(&projects, SPELLING) });
        cx.spawn_in(window, async move |project, cx| {
            let written = writing.await;
            let _ = project.update_in(cx, |project, window, cx| match written {
                Ok(sample) => project.open_folder(sample.folder, window, cx),
                Err(error) => cx.emit(ProjectEvent::Problem(Problem::plain(
                    "The sample project was not created",
                    error.to_string(),
                ))),
            });
        })
        .detach();
    }

    fn end_at_once(&mut self, cx: &mut Context<Self>) {
        for open in &self.open {
            open.chapter
                .update(cx, |chapter, cx| chapter.end_at_once(cx));
        }
        if let Some((kept, folder)) = self.take_kept() {
            project_settings::close(kept, &folder);
        }
        if let Some(settings) = self.settings.take() {
            self.computer.settings.close(settings);
        }
    }

    fn settings_place(&self, folder: PathBuf) -> SettingsPlace {
        SettingsPlace {
            folder,
            work_folder: self.computer.work_folder(),
            bell: self.bell_of_project.clone(),
        }
    }

    fn take_kept(&mut self) -> Option<(ProjectStore, PathBuf)> {
        self.kept.take().zip(self.folder.clone())
    }

    fn follow_settings(&mut self, cx: &mut Context<Self>) {
        let Some(kept) = &self.kept else {
            return;
        };
        let problem = kept.status().problem;
        let settings = kept.settings();
        if self.look.follow(&settings) {
            self.show_look(cx);
        }
        let order = project_settings::chapter_order(&settings);
        if self.order != order {
            self.order = order;
            self.arrange(cx);
        }
        let extension_values = project_settings::extension_values(&settings);
        if self.extension_values != extension_values {
            self.extension_values = extension_values;
            cx.notify();
        }
        if let Some(error) = problem.as_ref().filter(|_| !self.is_save_problem_told) {
            let text = format!(
                "The settings of the project can't be saved yet. {}",
                in_plain_words(error)
            );
            cx.emit(ProjectEvent::Message(text.into()));
        }
        self.is_save_problem_told = problem.is_some();
    }

    pub const fn computer(&self) -> &Arc<Computer> {
        &self.computer
    }

    fn show_look(&mut self, cx: &mut Context<Self>) {
        self.closed_headings.forget();
        for open in &self.open {
            let chapter = open.chapter.read(cx);
            let names = self.running_names(chapter.path());
            let views: Vec<_> = chapter.views().cloned().collect();
            for view in views {
                let names = names.clone();
                view.update(cx, |view, cx| {
                    view.set_written_styles(self.look.shared_written());
                    view.wear(&self.look.styles, (&self.look.setup, names), cx);
                });
            }
        }
        cx.notify();
    }

    fn running_names(&self, chapter: &Path) -> RunningNames {
        RunningNames {
            project: self.folder().map(title).unwrap_or_default().into(),
            chapter: name_of(chapter).into(),
        }
    }

    pub fn page_setup(&self) -> &PageSetup {
        &self.look.setup
    }

    pub fn styles(&self) -> &Styles {
        self.look.written()
    }

    pub(super) fn await_place(&mut self, place: Option<AwaitedPlace>) {
        self.awaited = place;
    }

    pub fn shared_styles(&self) -> &Arc<ResolvedStyles> {
        &self.look.styles
    }

    pub fn resolved_styles(&self) -> &ResolvedStyles {
        &self.look.styles
    }

    pub fn fonts(&self) -> &Fonts {
        &self.fonts
    }

    pub fn font_families(&self) -> Vec<String> {
        self.fonts.clone().families()
    }

    pub fn can_change_look(&self) -> bool {
        self.folder.is_some() && !self.is_settings_file_unreadable
    }

    pub fn change_page_setup(
        &mut self,
        change: impl FnOnce(&mut PageSetup),
        cx: &mut Context<Self>,
    ) {
        let mut setup = self.look.setup.clone();
        change(&mut setup);
        if setup != self.look.setup && self.can_change_look() {
            self.look.setup = setup;
            self.show_look(cx);
            match &self.kept {
                Some(kept) => project_settings::keep_setup(kept, &self.look.setup),
                None => self.create_settings(cx),
            }
        }
    }

    pub fn change_styles(&mut self, change: impl FnOnce(&mut Styles), cx: &mut Context<Self>) {
        if !self.can_change_look() {
            return;
        }
        let Some(former) = self.look.change_styles(change) else {
            return;
        };
        self.show_look(cx);
        match &self.kept {
            Some(kept) => project_settings::keep_styles(kept, &former, self.look.written()),
            None => self.create_settings(cx),
        }
    }

    pub fn language(&self, cx: &App) -> String {
        let chosen = self.look.language.clone();
        chosen.unwrap_or_else(|| system_language(cx))
    }

    pub fn own_words(&self) -> &OwnWords {
        &self.look.own_words
    }

    pub fn change_words(
        &mut self,
        change: impl FnOnce(&mut OwnWords) -> bool,
        cx: &mut Context<Self>,
    ) {
        if !self.can_change_look() || !change(&mut self.look.own_words) {
            return;
        }
        match &self.kept {
            Some(kept) => project_settings::keep_words(kept, &self.look.own_words),
            None => self.create_settings(cx),
        }
        cx.notify();
    }

    pub fn choose_language(&mut self, tag: &str, cx: &mut Context<Self>) {
        if !self.can_change_look() || self.look.language.as_deref() == Some(tag) {
            return;
        }
        self.look.language = Some(tag.to_owned());
        match &self.kept {
            Some(kept) => project_settings::keep_language(kept, tag),
            None => self.create_settings(cx),
        }
        cx.notify();
    }

    pub fn extension_values(&self, extension: &str) -> Settings {
        let start = extension_value_name(extension, "");
        let values = self.extension_values.iter();
        let own = values.filter_map(|(name, value)| Some((name.strip_prefix(&start)?, value)));
        own.map(|(key, value)| (key.to_owned(), value.clone()))
            .collect()
    }

    pub fn set_extension_value(
        &mut self,
        extension: &str,
        key: &str,
        value: Option<Value>,
        cx: &mut Context<Self>,
    ) {
        let name = extension_value_name(extension, key);
        if self.extension_values.get(&name) == value.as_ref() || !self.can_change_look() {
            return;
        }
        match &value {
            Some(value) => self.extension_values.insert(name.clone(), value.clone()),
            None => self.extension_values.remove(&name),
        };
        match (&self.kept, value) {
            (Some(kept), Some(value)) => kept.set(&name, value),
            (Some(kept), None) => kept.remove(&name),
            (None, _) => self.create_settings(cx),
        }
        cx.notify();
    }

    fn create_settings(&mut self, cx: &mut Context<Self>) {
        let folder = self.folder.clone().filter(|_| self.creating.is_none());
        let Some(folder) = folder else {
            return;
        };
        let place = self.settings_place(folder);
        let creating = cx.background_spawn(async move { place.create() });
        self.creating = Some(cx.spawn(async move |project, cx| {
            let created = creating.await;
            let _ = project.update(cx, |project, cx| {
                project.creating = None;
                match created {
                    Ok(kept) => {
                        let look = &project.look;
                        project_settings::keep_setup(&kept, &look.setup);
                        project_settings::keep_styles(&kept, &Styles::default(), look.written());
                        if let Some(tag) = &look.language {
                            project_settings::keep_language(&kept, tag);
                        }
                        project_settings::keep_words(&kept, &look.own_words);
                        project_settings::keep_chapter_order(&kept, &project.order);
                        for (name, value) in &project.extension_values {
                            kept.set(name, value.clone());
                        }
                        project.kept = Some(kept);
                    }
                    Err(error) => cx.emit(ProjectEvent::Problem(Problem::plain(
                        "The settings of the project were not saved",
                        in_plain_words(&error),
                    ))),
                }
            });
        }));
    }
}

fn with_extension(path: PathBuf) -> PathBuf {
    if is_document_name(&path) {
        return path;
    }
    let mut name = path.into_os_string();
    name.push(format!(".{DOCUMENT_EXTENSION}"));
    name.into()
}

fn tell_about_copy(path: &Path, missing: &[String], cx: &mut Context<Project>) {
    if !missing.is_empty() {
        let text = format!(
            "{} pictures of {} could not be read and are missing in the new file.",
            missing.len(),
            quoted(path)
        );
        cx.emit(ProjectEvent::Problem(Problem::plain(
            "Some pictures are missing",
            text,
        )));
    }
}

pub(super) fn chosen(
    answer: Result<Option<PathBuf>, String>,
    project: &WeakEntity<Project>,
    cx: &mut AsyncWindowContext,
) -> Option<PathBuf> {
    answer.unwrap_or_else(|error| {
        let problem = Problem::plain("The system's file window can't be opened", error);
        let _ = project.update(cx, |_, cx| cx.emit(ProjectEvent::Problem(problem)));
        None
    })
}
