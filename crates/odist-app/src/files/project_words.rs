use super::project::Project;
use gpui::{AppContext, Context, Task};
use odist_core::Document;
use odist_search::TextCounter;
use odist_store::read_document;
use odist_workspace::ProjectPath;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

const PAUSE_BETWEEN_COUNTS: Duration = Duration::from_millis(200);

#[derive(Default)]
pub(super) struct ProjectWords {
    is_wanted: bool,
    known: BTreeMap<ProjectPath, Counted>,
    total: Option<usize>,
    counting: Option<Task<()>>,
}

#[derive(Default)]
struct Counted {
    document: Option<Document>,
    counter: Box<TextCounter>,
    words: usize,
}

enum Uncounted {
    Open(Document, Box<TextCounter>),
    Closed(PathBuf),
}

impl Uncounted {
    fn count(self) -> Counted {
        let (document, mut counter) = match self {
            Self::Open(document, counter) => (Some(document), counter),
            Self::Closed(file) => (read_document(&file).ok(), Box::default()),
        };
        let counts = document.as_ref().map(|document| counter.count(document));
        Counted {
            words: counts.unwrap_or_default().words,
            document,
            counter,
        }
    }
}

impl ProjectWords {
    pub(super) fn start_over(&mut self) {
        self.forget();
        self.total = None;
    }

    pub(super) fn forget(&mut self) {
        *self = Self {
            is_wanted: self.is_wanted,
            total: self.total,
            ..Self::default()
        };
    }
}

impl Project {
    pub fn words(&self) -> Option<usize> {
        self.words.total
    }

    pub fn want_words(&mut self, is_wanted: bool, cx: &mut Context<Self>) {
        if self.words.is_wanted != is_wanted {
            self.words.is_wanted = is_wanted;
            self.follow_words(cx);
        }
    }

    pub(super) fn follow_words(&mut self, cx: &mut Context<Self>) {
        if !self.words.is_wanted || self.words.counting.is_some() {
            return;
        }
        let mut uncounted = Vec::new();
        for chapter in self.text_chapters().cloned().collect::<Vec<_>>() {
            let Some(file) = self.path_of(&chapter) else {
                continue;
            };
            let open = self.chapter_at(&file, cx);
            let open = open.map(|open| {
                let view = open.read(cx).view().read(cx);
                view.page().document().clone()
            });
            let known = self.words.known.get_mut(&chapter);
            let work = match (open, known) {
                (Some(document), Some(known)) if known.document.as_ref() != Some(&document) => {
                    Uncounted::Open(document, std::mem::take(&mut known.counter))
                }
                (Some(document), None) => Uncounted::Open(document, Box::default()),
                (None, None) => Uncounted::Closed(file),
                (_, Some(_)) => continue,
            };
            uncounted.push((chapter, work));
        }
        if uncounted.is_empty() {
            return self.add_up_words(cx);
        }
        let counting = cx.background_spawn(async move {
            let counted = uncounted.into_iter();
            let counted = counted.map(|(chapter, work)| (chapter, work.count()));
            counted.collect::<Vec<_>>()
        });
        self.words.counting = Some(cx.spawn(async move |project, cx| {
            let counted = counting.await;
            let _ = project.update(cx, |project, cx| {
                project.words.known.extend(counted);
                project.add_up_words(cx);
            });
            cx.background_executor().timer(PAUSE_BETWEEN_COUNTS).await;
            let _ = project.update(cx, |project, cx| {
                project.words.counting = None;
                project.follow_words(cx);
            });
        }));
    }

    fn add_up_words(&mut self, cx: &mut Context<Self>) {
        let chapters = self.chapters().iter();
        let words = chapters.filter_map(|chapter| self.words.known.get(chapter));
        let total = Some(words.map(|counted| counted.words).sum());
        if self.words.total != total {
            self.words.total = total;
            cx.notify();
        }
    }
}
