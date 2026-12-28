use super::computer::Computer;
use super::mailbox::{Sender, mailbox};
use super::problem::{publication_text, quoted};
use super::saver::Saver;
use crate::editor::{EditorView, Page, PictureWanted, PicturesCopied, PicturesPasted, Writing};
use gpui::{
    App, AppContext, AsyncApp, Context, Entity, EventEmitter, SharedString, Subscription, Task,
    WeakEntity, Window,
};
use odist_core::style::Styles;
use odist_core::{Document, EventRef, Id, LogEntry, PageSetup, ResolvedStyles, RunningNames};
use odist_interchange::{Asset, Assets, assets_used_by};
use odist_layout::PictureState;
use odist_store::{
    AssetResult, Closed, CopyAs, CopyResult, DocumentStore, SaveStatus, StoreError, Unsaved,
};
use odist_text::{Fonts, Typesetter};
use odist_workspace::{PaneId, decoded};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

pub const SAVING_SHOWN_AFTER: Duration = Duration::from_millis(400);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveState {
    Saved,
    Saving,
    OnThisComputerOnly,
    Gone,
    NotSaved(StoreError),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ended {
    Saved,
    OnThisComputerOnly(StoreError),
    Gone,
    NotSaved(StoreError),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChapterEvent {
    Message(SharedString),
    Disappeared,
}

pub struct ShownIn {
    pub all: Vec<PaneId>,
    pub with_this: Vec<PaneId>,
    pub used: PaneId,
}

pub struct ChapterLook {
    pub styles: Arc<ResolvedStyles>,
    pub written: Arc<Styles>,
    pub setup: PageSetup,
    pub names: RunningNames,
    pub typesetter: Typesetter,
    pub author: Id,
}

pub struct Chapter {
    path: PathBuf,
    views: Vec<ChapterView>,
    used: usize,
    computer: Arc<Computer>,
    saver: Option<Box<dyn Saver>>,
    left: Option<Unsaved>,
    brought: Assets,
    brought_unsaved: Vec<Asset>,
    pictures_on_their_way: usize,
    trouble: Option<StoreError>,
    is_shared: bool,
    is_gone: bool,
    holds_back: bool,
    wants_checkpoint: bool,
    close_when_back: Option<Sender<Ended>>,
    closing: Option<Sender<Ended>>,
    bell: Sender<()>,
    showing_state: Option<Task<()>>,
    _listening: Task<()>,
}

struct ChapterView {
    pane: PaneId,
    view: Entity<EditorView>,
    _changes: [Subscription; 4],
}

fn recent_changes(store: &DocumentStore) -> Vec<LogEntry> {
    if store.is_read_only() {
        return Vec::new();
    }
    store.recent_changes().unwrap_or_else(|error| {
        eprintln!("The recent changes of a chapter can't be undone: {error}");
        Vec::new()
    })
}

impl EventEmitter<ChapterEvent> for Chapter {}

impl Chapter {
    pub fn open(
        path: PathBuf,
        store: DocumentStore,
        look: ChapterLook,
        computer: Arc<Computer>,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<Entity<Self>, StoreError> {
        let writing = Writing {
            agent: look.author,
            author: look.author,
            next_sequence: store.next_sequence(look.author)?,
            head: store.head(),
            recent: recent_changes(&store),
        };
        let document = store.document().clone();
        let mut page =
            Page::resume(document, writing, look.styles, look.typesetter).on_paper(&look.setup);
        page.set_running_names(look.names);
        let is_shared = store.is_working_copy();
        let chapter = cx.new(|cx| Self::showing(page, path, is_shared, computer, window, cx));
        chapter.update(cx, |chapter, cx| {
            chapter
                .view()
                .update(cx, |view, _| view.set_written_styles(look.written));
            chapter.start_saving(store, cx)
        })?;
        Ok(chapter)
    }

    fn showing(
        page: Page,
        path: PathBuf,
        is_shared: bool,
        computer: Arc<Computer>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let view = cx.new(|cx| EditorView::new(page, window, cx));
        let (bell, mut rings) = mailbox();
        let listening = cx.spawn(async move |chapter: WeakEntity<Self>, cx| {
            while rings.next().await.is_some() {
                if chapter.update(cx, Self::saver_changed).is_err() {
                    return;
                }
            }
        });
        Self {
            path,
            views: vec![Self::follow_view(PaneId::default(), view, cx)],
            used: 0,
            computer,
            saver: None,
            left: None,
            brought: Assets::new(),
            brought_unsaved: Vec::new(),
            pictures_on_their_way: 0,
            trouble: None,
            is_shared,
            is_gone: false,
            holds_back: false,
            wants_checkpoint: false,
            close_when_back: None,
            closing: None,
            bell,
            showing_state: None,
            _listening: listening,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn follow_view(pane: PaneId, view: Entity<EditorView>, cx: &mut Context<Self>) -> ChapterView {
        let changes = [
            cx.observe(&view, |chapter, _, cx| chapter.hand_over(cx)),
            cx.subscribe(&view, |chapter, _, wanted: &PictureWanted, cx| {
                chapter.load_picture(wanted.0.clone(), cx);
            }),
            cx.subscribe(&view, |chapter, view, copied: &PicturesCopied, cx| {
                chapter.complete_copy(&view, copied.0.clone(), cx);
            }),
            cx.subscribe(&view, |chapter, _, pasted: &PicturesPasted, cx| {
                for (id, asset) in &pasted.0 {
                    chapter.bring_picture(id, asset, cx);
                }
            }),
        ];
        ChapterView {
            pane,
            view,
            _changes: changes,
        }
    }

    pub fn view(&self) -> &Entity<EditorView> {
        &self.views[self.used].view
    }

    pub fn views(&self) -> impl Iterator<Item = &Entity<EditorView>> {
        self.views.iter().map(|shown| &shown.view)
    }

    pub fn view_in(&self, pane: PaneId) -> Option<&Entity<EditorView>> {
        let shown = self.views.iter().find(|shown| shown.pane == pane);
        shown.map(|shown| &shown.view)
    }

    fn in_every_view(
        &self,
        cx: &mut Context<Self>,
        act: impl Fn(&mut EditorView, &mut Context<EditorView>),
    ) {
        for shown in &self.views {
            shown.view.update(cx, &act);
        }
    }

    pub fn appear_in(
        &mut self,
        panes: &ShownIn,
        fonts: &Fonts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for pane in &panes.with_this {
            if self.view_in(*pane).is_some() {
                continue;
            }
            let is_on_screen = |shown: &ChapterView| panes.with_this.contains(&shown.pane);
            if self.views.iter().any(is_on_screen) {
                let typesetter = Typesetter::new(fonts.clone());
                let view = EditorView::beside(self.view(), typesetter, window, cx);
                self.views.push(Self::follow_view(*pane, view, cx));
            } else {
                self.views[self.used].pane = *pane;
            }
        }
        let last_used = self.views[self.used].view.entity_id();
        let is_kept = |shown: &ChapterView| panes.all.contains(&shown.pane);
        if self.views.iter().any(is_kept) {
            self.views.retain(is_kept);
        } else {
            self.views
                .retain(|shown| shown.view.entity_id() == last_used);
        }
        let places = || self.views.iter().enumerate();
        let in_used_pane = places()
            .find(|(_, shown)| panes.with_this.contains(&panes.used) && shown.pane == panes.used);
        let as_before = || places().find(|(_, shown)| shown.view.entity_id() == last_used);
        let used = in_used_pane.or_else(as_before);
        self.used = used.map_or(0, |(place, _)| place);
    }

    pub fn state(&self) -> SaveState {
        let status = self.status();
        if let Some(problem) = status.save_problem.or_else(|| self.trouble.clone()) {
            return SaveState::NotSaved(problem);
        }
        if self.is_gone {
            return SaveState::Gone;
        }
        let is_slow = |since: std::time::Instant| since.elapsed() >= SAVING_SHOWN_AFTER;
        if status.unsaved_since.is_some_and(is_slow) {
            return SaveState::Saving;
        }
        if status.publish_problem.is_some() {
            return SaveState::OnThisComputerOnly;
        }
        SaveState::Saved
    }

    fn status(&self) -> SaveStatus {
        self.saver
            .as_ref()
            .map(|saver| saver.status())
            .unwrap_or_default()
    }

    pub fn head(&self, cx: &App) -> Option<EventRef> {
        self.view().read(cx).page().head()
    }

    pub fn is_closing(&self) -> bool {
        self.closing.is_some() || self.close_when_back.is_some()
    }

    pub fn is_saved(&self) -> bool {
        let status = self.status();
        self.saver.is_some() && status.unsaved_since.is_none() && status.save_problem.is_none()
    }

    pub fn save_now(&mut self, cx: &mut Context<Self>) {
        self.hand_over(cx);
        if let Some(saver) = &self.saver {
            saver.save_now();
        }
        self.wants_checkpoint = true;
        cx.notify();
    }

    pub fn has_reached_checkpoint(&self) -> bool {
        self.wants_checkpoint
            && self.state() == SaveState::Saved
            && self.is_saved()
            && !self.status().has_unpublished_changes
    }

    fn start_saving(
        &mut self,
        store: DocumentStore,
        cx: &mut Context<Self>,
    ) -> Result<(), StoreError> {
        let bell = self.bell.clone();
        let changed = Box::new(move || bell.send(()));
        let started = self.computer.start_saving(store, changed);
        match started {
            Ok(saver) => {
                self.saver = Some(saver);
                self.trouble = None;
                self.holds_back = false;
                if let (Some(saver), Some(left)) = (&self.saver, self.left.take()) {
                    saver.save(left);
                }
                self.in_every_view(cx, EditorView::load_missing_pictures_again);
                self.hand_over(cx);
                Ok(())
            }
            Err(error) => {
                self.trouble = Some(error.clone());
                Err(error)
            }
        }
    }

    fn hand_over(&mut self, cx: &mut Context<Self>) {
        self.in_every_view(cx, EditorView::follow_other_views);
        let has_changes = self.view().read(cx).page().has_unsaved_changes();
        let has_news = has_changes || !self.brought_unsaved.is_empty();
        if !has_news || self.holds_back || self.closing.is_some() {
            return;
        }
        self.wants_checkpoint = false;
        let Some(saver) = &self.saver else {
            cx.notify();
            return;
        };
        let changes = self.view().update(cx, |view, _| view.take_changes());
        let document = self.view().read(cx).page().document().clone();
        let assets = std::mem::take(&mut self.brought_unsaved);
        saver.save(Unsaved {
            document,
            entries: changes,
            assets,
        });
        self.showing_state.get_or_insert_with(|| {
            cx.spawn(async move |chapter, cx| {
                cx.background_executor().timer(SAVING_SHOWN_AFTER).await;
                let _ = chapter.update(cx, |chapter, cx| {
                    chapter.showing_state = None;
                    cx.notify();
                });
            })
        });
        cx.notify();
    }

    fn saver_changed(&mut self, cx: &mut Context<Self>) {
        let is_ready = self
            .saver
            .as_ref()
            .is_some_and(|saver| saver.is_ready_to_close());
        if self.closing.is_some() && is_ready {
            self.finish_closing(cx);
        }
        let news = self.saver.as_ref().map(|saver| saver.take_publications());
        for published in news.iter().flatten() {
            if let Some(text) = publication_text(&self.path, published) {
                cx.emit(ChapterEvent::Message(text.into()));
            }
        }
        self.look_for_the_file(cx);
        cx.notify();
    }

    fn look_for_the_file(&self, cx: &mut Context<Self>) {
        if self.is_shared || self.saver.is_none() {
            return;
        }
        let path = self.path.clone();
        let looking = cx.background_spawn(async move {
            let is_gone = is_gone(&path);
            (path, is_gone)
        });
        cx.spawn(async move |chapter, cx| {
            let (path, is_gone) = looking.await;
            let _ = chapter.update(cx, |chapter, cx| {
                let is_news = is_gone && !chapter.is_gone;
                if chapter.path != path || chapter.saver.is_none() || chapter.holds_back {
                    return;
                }
                chapter.is_gone = is_gone;
                if is_news {
                    cx.emit(ChapterEvent::Disappeared);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) -> Task<Ended> {
        self.in_every_view(cx, EditorView::finish_composing);
        let (sender, mut ended) = mailbox();
        if self.holds_back || self.pictures_on_their_way > 0 {
            self.close_when_back = Some(sender);
        } else {
            self.close_and_tell(sender, cx);
        }
        cx.spawn(async move |_, _| {
            let stopped = || StoreError::Unreachable("saving has stopped".into());
            let ended = ended.next().await;
            ended.unwrap_or_else(|| Ended::NotSaved(stopped()))
        })
    }

    fn close_and_tell(&mut self, sender: Sender<Ended>, cx: &mut Context<Self>) {
        self.hand_over(cx);
        if !self.is_shared && is_gone(&self.path) {
            self.is_gone = true;
            sender.send(Ended::Gone);
        } else if let Some(saver) = &self.saver {
            saver.start_closing();
            self.closing = Some(sender);
            self.bell.send(());
        } else if self.left.is_none() && !self.view().read(cx).page().has_unsaved_changes() {
            sender.send(Ended::Saved);
        } else {
            self.close_after_reconnecting(sender, cx);
        }
    }

    fn stop_holding_back(&mut self, cx: &mut Context<Self>) {
        self.holds_back = false;
        self.hand_over(cx);
        self.close_when_ready(cx);
    }

    fn close_when_ready(&mut self, cx: &mut Context<Self>) {
        if self.holds_back || self.pictures_on_their_way > 0 {
            return;
        }
        if let Some(sender) = self.close_when_back.take() {
            self.close_and_tell(sender, cx);
        }
    }

    fn finish_closing(&mut self, cx: &mut Context<Self>) {
        let Some((saver, sender)) = self.saver.take().zip(self.closing.take()) else {
            return;
        };
        let Closed {
            unsaved,
            still_open,
            outcome,
        } = saver.close();
        if let Ok(published) = &outcome
            && let Some(text) = publication_text(&self.path, published)
        {
            cx.emit(ChapterEvent::Message(text.into()));
        }
        let Some(unsaved) = unsaved else {
            if let Err(error) = outcome
                && self.is_shared
            {
                let text = format!(
                    "The latest changes to {} are safe on this computer, but its folder can't be \
                     updated now. Odist tries again the next time it starts.",
                    quoted(&self.path)
                );
                cx.emit(ChapterEvent::Message(text.into()));
                if !self.view().read(cx).page().has_unsaved_changes() {
                    sender.send(Ended::OnThisComputerOnly(error));
                    return;
                }
            }
            self.close_again_if_text_came_meanwhile(sender, cx);
            return;
        };
        let error = outcome.err().unwrap_or(StoreError::Missing);
        self.left = Some(unsaved);
        self.trouble = Some(error.clone());
        if let Some(store) = still_open {
            let _ = self.start_saving(store, cx);
        }
        sender.send(Ended::NotSaved(error));
    }

    fn close_again_if_text_came_meanwhile(
        &mut self,
        sender: Sender<Ended>,
        cx: &mut Context<Self>,
    ) {
        if !self.view().read(cx).page().has_unsaved_changes() {
            sender.send(Ended::Saved);
            return;
        }
        self.close_after_reconnecting(sender, cx);
    }

    fn close_after_reconnecting(&mut self, sender: Sender<Ended>, cx: &mut Context<Self>) {
        let reconnected = self.reconnect(cx);
        cx.spawn(async move |chapter, cx| {
            let ended = match reconnected.await {
                Ok(()) => match chapter.update(cx, Self::close) {
                    Ok(closing) => closing.await,
                    Err(_) => return,
                },
                Err(error) => Ended::NotSaved(error),
            };
            sender.send(ended);
        })
        .detach();
    }

    fn head_in_file(&self, cx: &Context<Self>) -> Option<EventRef> {
        let page = self.view().read(cx).page();
        let left = self.left.iter().flat_map(|left| &left.entries);
        let unsaved = page.changes();
        let oldest = left.chain(&unsaved).next();
        oldest.map_or_else(|| page.head(), |entry| entry.parents.first().copied())
    }

    pub fn reconnect(&mut self, cx: &mut Context<Self>) -> Task<Result<(), StoreError>> {
        let (computer, path) = (self.computer.clone(), self.path.clone());
        let head = self.head_in_file(cx);
        let opened = cx.background_spawn(async move { computer.open_after(&path, head) });
        cx.spawn(async move |chapter, cx| {
            let opened = opened.await;
            adopt(&chapter, opened, cx)
        })
    }

    pub fn move_to(&mut self, target: PathBuf, cx: &mut Context<Self>) -> Task<Ended> {
        let closing = self.close(cx);
        let path = self.path.clone();
        cx.spawn(async move |chapter, cx| {
            let to = target.clone();
            let moved = match closing.await {
                Ended::Saved => {
                    let moving =
                        cx.background_spawn(async move { odist_store::move_document(&path, &to) });
                    moving.await
                }
                Ended::OnThisComputerOnly(error) => Err(error),
                ended => return ended,
            };
            let reconnected = chapter.update(cx, |chapter, cx| {
                if moved.is_ok() {
                    chapter.path = target;
                }
                chapter.reconnect(cx)
            });
            let reconnected = match reconnected {
                Ok(reconnected) => reconnected.await,
                Err(_) => return Ended::Saved,
            };
            match moved.and(reconnected) {
                Ok(()) => Ended::Saved,
                Err(error) => Ended::NotSaved(error),
            }
        })
    }

    pub fn copy_to(
        &mut self,
        path: PathBuf,
        copy_as: CopyAs,
        cx: &mut Context<Self>,
    ) -> Task<CopyResult> {
        self.in_every_view(cx, EditorView::finish_composing);
        self.hand_over(cx);
        if let Some(saver) = &self.saver {
            let (sender, mut answer) = mailbox();
            saver.request_copy(path, copy_as, Box::new(move |copied| sender.send(copied)));
            return cx.spawn(async move |_, _| {
                let stopped = || StoreError::Unreachable("saving has stopped".into());
                answer.next().await.unwrap_or_else(|| Err(stopped()))
            });
        }
        let document = copy_as.document(self.view().read(cx).page().document());
        cx.background_spawn(async move {
            DocumentStore::create(&path, &document, &[])?.close()?;
            let used = odist_interchange::assets_used_by(&document);
            Ok(used.into_iter().map(str::to_owned).collect())
        })
    }

    pub fn put_back(&mut self, cx: &mut Context<Self>) -> Task<CopyResult> {
        self.hand_over(cx);
        self.holds_back = true;
        let path = self.path.clone();
        let folder = path.parent().map(Path::to_owned);
        let made =
            cx.background_spawn(async move { folder.map_or(Ok(()), std::fs::create_dir_all) });
        cx.spawn(async move |chapter, cx| {
            let made = made.await.map_err(StoreError::from);
            let gone = || StoreError::Unreachable("the window is closed".into());
            let copied = match made {
                Ok(()) => match chapter.update(cx, |chapter, cx| {
                    chapter.copy_to(chapter.path.clone(), CopyAs::SameChapter, cx)
                }) {
                    Ok(copying) => copying.await,
                    Err(_) => return Err(gone()),
                },
                Err(error) => Err(error),
            };
            let opened = match &copied {
                Ok(_) => {
                    let computer = chapter.read_with(cx, |chapter, _| chapter.computer.clone());
                    let computer = computer.map_err(|_| gone())?;
                    cx.background_spawn(async move { computer.open(&path) })
                        .await
                        .map(|opened| opened.store)
                }
                Err(error) => Err(error.clone()),
            };
            let is_back = match opened {
                Ok(store) => {
                    let _ = chapter.update(cx, |chapter, _| {
                        chapter.left = None;
                        chapter.is_gone = false;
                    });
                    adopt(&chapter, Ok(store), cx)
                }
                Err(error) => Err(error),
            };
            let _ = chapter.update(cx, Self::stop_holding_back);
            is_back.and(copied)
        })
    }

    pub fn read_picture(&self, asset: &str, cx: &App) -> Task<Option<Asset>> {
        if let Some(brought) = self.brought.get(asset) {
            return Task::ready(Some(brought.clone()));
        }
        let Some(saver) = &self.saver else {
            return Task::ready(None);
        };
        let (sender, mut answer) = mailbox::<AssetResult>();
        saver.request_asset(asset, Box::new(move |found| sender.send(found)));
        cx.spawn(async move |_| answer.next().await.and_then(Result::ok).flatten())
    }

    pub fn read_pictures(&self, document: &Document, cx: &App) -> Task<Assets> {
        let used = assets_used_by(document);
        let used: Vec<String> = used.into_iter().map(str::to_owned).collect();
        let readings: Vec<_> = used.iter().map(|id| self.read_picture(id, cx)).collect();
        cx.spawn(async move |_| {
            let mut assets = Assets::new();
            for (id, reading) in used.into_iter().zip(readings) {
                if let Some(asset) = reading.await {
                    assets.insert(id, asset);
                }
            }
            assets
        })
    }

    fn complete_copy(&self, view: &Entity<EditorView>, fragment: Document, cx: &mut Context<Self>) {
        let reading = self.read_pictures(&fragment, cx);
        let view = view.downgrade();
        cx.spawn(async move |_, cx| {
            let assets = reading.await;
            let _ = view.update(cx, |view, cx| {
                view.add_copied_pictures(&fragment, &assets, cx);
            });
        })
        .detach();
    }

    pub fn bring_picture(&mut self, id: &str, asset: &Asset, cx: &mut Context<Self>) {
        if self.brought.contains_key(id) {
            return;
        }
        self.brought.insert(id.to_owned(), asset.clone());
        self.brought_unsaved.push(asset.clone());
        self.in_every_view(cx, EditorView::load_missing_pictures_again);
        self.hand_over(cx);
    }

    pub fn expect_picture(&mut self) {
        self.pictures_on_their_way += 1;
    }

    pub fn receive_picture(&mut self, id: &str, asset: Option<&Asset>, cx: &mut Context<Self>) {
        self.pictures_on_their_way = self.pictures_on_their_way.saturating_sub(1);
        if let Some(asset) = asset {
            self.bring_picture(id, asset, cx);
        }
        self.close_when_ready(cx);
    }

    fn load_picture(&mut self, asset: Arc<str>, cx: &mut Context<Self>) {
        let reading = self.read_picture(&asset, cx);
        cx.spawn(async move |chapter, cx| {
            let found = reading.await;
            let picture = cx.background_spawn(async move {
                let bitmap = found.as_ref().and_then(decoded);
                bitmap.map_or(PictureState::Missing, |bitmap| {
                    PictureState::Ready(Arc::new(bitmap))
                })
            });
            let picture = picture.await;
            let _ = chapter.update(cx, |chapter, cx| chapter.show_picture(&asset, picture, cx));
        })
        .detach();
    }

    fn show_picture(&self, asset: &str, picture: PictureState, cx: &mut Context<Self>) {
        self.in_every_view(cx, |view, cx| {
            view.set_picture(asset, picture.clone(), cx);
        });
    }

    pub fn end_at_once(&mut self, cx: &mut Context<Self>) {
        self.hand_over(cx);
        if let Some(saver) = self.saver.take() {
            let closed = saver.close();
            if let Some(left) = closed.unsaved {
                self.left = Some(left);
                eprintln!("{} could not be saved at the end", quoted(&self.path));
            }
        }
    }
}

fn is_gone(path: &Path) -> bool {
    matches!(path.try_exists(), Ok(false))
}

fn adopt(
    chapter: &WeakEntity<Chapter>,
    opened: Result<DocumentStore, StoreError>,
    cx: &mut AsyncApp,
) -> Result<(), StoreError> {
    let adopted = chapter.update(cx, |chapter, cx| match opened {
        Ok(store) => chapter.start_saving(store, cx),
        Err(error) => {
            chapter.trouble = Some(error.clone());
            cx.notify();
            Err(error)
        }
    });
    adopted.unwrap_or(Ok(()))
}
