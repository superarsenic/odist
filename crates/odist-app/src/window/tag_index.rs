use crate::editor::KnownTags;
use crate::files::Project;
use gpui::{AppContext, Context, Entity, Task};
use odist_core::{Document, Id, TagCount, count_tags, tag_key};
use odist_store::read_document;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

const PAUSE_BETWEEN_COUNTS: Duration = Duration::from_millis(200);

type Revision = (Id, u64);

struct Counted {
    revision: Option<Revision>,
    tags: Vec<TagCount>,
}

struct Wanted {
    file: PathBuf,
    open: Option<(Revision, Document)>,
}

impl Wanted {
    fn count(self) -> (PathBuf, Counted) {
        let revision = self.open.as_ref().map(|(revision, _)| *revision);
        let document = match self.open {
            Some((_, document)) => Some(document),
            None => read_document(&self.file).ok(),
        };
        let tags = document.as_ref().map(count_tags).unwrap_or_default();
        (self.file, Counted { revision, tags })
    }
}

#[derive(Default)]
pub struct TagIndex {
    chapters: HashMap<PathBuf, Counted>,
    all: Arc<[TagCount]>,
    counting: Option<Task<()>>,
}

fn joined<'a>(chapters: impl Iterator<Item = &'a Counted>) -> Arc<[TagCount]> {
    let mut all: BTreeMap<String, TagCount> = BTreeMap::new();
    for tag in chapters.flat_map(|chapter| &chapter.tags) {
        let known = all.entry(tag_key(&tag.name)).or_insert_with(|| TagCount {
            name: tag.name.clone(),
            count: 0,
        });
        known.count += tag.count;
        if tag.name < known.name {
            known.name = tag.name.clone();
        }
    }
    all.into_values().collect()
}

impl TagIndex {
    pub fn all(&self) -> &Arc<[TagCount]> {
        &self.all
    }

    pub fn forget(&mut self) {
        self.chapters.clear();
        self.counting = None;
    }

    pub fn follow(&mut self, project: &Entity<Project>, is_wanted: bool, cx: &mut Context<Self>) {
        if !is_wanted {
            self.forget();
            self.show(cx);
            return;
        }
        if self.counting.is_some() {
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
            let is_counted = self.chapters.get(&file).is_some_and(|counted| {
                let revision = open.as_ref().map(|(revision, _)| *revision);
                revision.is_none() || revision == counted.revision
            });
            files.push(file.clone());
            if !is_counted {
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
        self.counting = Some(cx.spawn(async move |index, cx| {
            let counting = cx.background_spawn(async move {
                let wanted = wanted.into_iter();
                wanted.map(Wanted::count).collect::<Vec<_>>()
            });
            let counted = counting.await;
            let _ = index.update(cx, |index, cx| {
                index.chapters.extend(counted);
                index.show(cx);
            });
            cx.background_executor().timer(PAUSE_BETWEEN_COUNTS).await;
            let _ = index.update(cx, |index, cx| {
                index.counting = None;
                if let Some(project) = project.upgrade() {
                    index.follow(&project, true, cx);
                }
            });
        }));
    }

    fn show(&mut self, cx: &mut Context<Self>) {
        let all = joined(self.chapters.values());
        if *all != *self.all {
            self.all = all;
            cx.set_global(KnownTags(Arc::clone(&self.all)));
            cx.notify();
        }
    }
}
