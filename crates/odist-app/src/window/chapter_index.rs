use crate::files::Project;
use gpui::{App, AppContext, Context, Entity, Task};
use odist_core::{Document, Id};
use odist_store::read_document;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

const PAUSE_BETWEEN_READINGS: Duration = Duration::from_millis(200);

type Revision = (Id, u64);

pub trait Gathered: Default + 'static {
    type Part: Send + 'static;

    fn read(document: &Document) -> Self::Part;

    fn gather<'a>(&mut self, parts: impl Iterator<Item = (&'a Path, &'a Self::Part)>) -> bool;

    fn publish(&self, _: &mut App) {}
}

struct Read<P> {
    revision: Option<Revision>,
    part: Option<P>,
}

struct Wanted {
    file: PathBuf,
    open: Option<(Revision, Document)>,
}

impl Wanted {
    fn read<K: Gathered>(self) -> (PathBuf, Read<K::Part>) {
        let revision = self.open.as_ref().map(|(revision, _)| *revision);
        let document = match self.open {
            Some((_, document)) => Some(document),
            None => read_document(&self.file).ok(),
        };
        let part = document.as_ref().map(K::read);
        (self.file, Read { revision, part })
    }
}

pub struct ChapterIndex<K: Gathered> {
    chapters: HashMap<PathBuf, Read<K::Part>>,
    kept: K,
    reading: Option<Task<()>>,
}

impl<K: Gathered> Default for ChapterIndex<K> {
    fn default() -> Self {
        Self {
            chapters: HashMap::new(),
            kept: K::default(),
            reading: None,
        }
    }
}

impl<K: Gathered> ChapterIndex<K> {
    pub fn kept(&self) -> &K {
        &self.kept
    }

    pub fn has_read_all(&self, files: impl IntoIterator<Item = PathBuf>) -> bool {
        let mut files = files.into_iter();
        files.all(|file| self.chapters.contains_key(&file))
    }

    pub fn forget(&mut self) {
        self.chapters.clear();
        self.reading = None;
    }

    pub fn follow(&mut self, project: &Entity<Project>, is_wanted: bool, cx: &mut Context<Self>) {
        if !is_wanted {
            self.forget();
            self.show(cx);
            return;
        }
        if self.reading.is_some() {
            return;
        }
        let shown = project.read(cx);
        let mut wanted = Vec::new();
        let mut files = Vec::new();
        for chapter in shown.text_chapters() {
            let Some(file) = shown.path_of(chapter) else {
                continue;
            };
            let open = shown.chapter_at(&file, cx).map(|open| {
                let page = open.read(cx).view().read(cx).page();
                let revision = (page.document().id(), page.revision());
                (revision, page.document().clone())
            });
            let is_read = self.chapters.get(&file).is_some_and(|read| {
                let revision = open.as_ref().map(|(revision, _)| *revision);
                revision.is_none() || revision == read.revision
            });
            files.push(file.clone());
            if !is_read {
                wanted.push(Wanted { file, open });
            }
        }
        let before = self.chapters.len();
        self.chapters.retain(|file, _| files.contains(file));
        if wanted.is_empty() {
            if self.chapters.len() != before {
                self.show(cx);
            }
            return;
        }
        let project = project.downgrade();
        self.reading = Some(cx.spawn(async move |index, cx| {
            let reading = cx.background_spawn(async move {
                let wanted = wanted.into_iter();
                wanted.map(Wanted::read::<K>).collect::<Vec<_>>()
            });
            let read = reading.await;
            let _ = index.update(cx, |index, cx| {
                index.chapters.extend(read);
                index.show(cx);
            });
            cx.background_executor().timer(PAUSE_BETWEEN_READINGS).await;
            let _ = index.update(cx, |index, cx| {
                index.reading = None;
                if let Some(project) = project.upgrade() {
                    index.follow(&project, true, cx);
                }
            });
        }));
    }

    fn show(&mut self, cx: &mut Context<Self>) {
        let parts = self.chapters.iter();
        let parts = parts.filter_map(|(file, read)| Some((file.as_path(), read.part.as_ref()?)));
        if self.kept.gather(parts) {
            self.kept.publish(cx);
            cx.notify();
        }
    }
}
